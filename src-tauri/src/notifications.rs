//! Scan after commit, on unlock, and while the desktop app is running.
use crate::commands::{AppState, ensure_app_unlocked};
use chrono::Local;
use rusqlite::{Connection, params};
use serde::Serialize;
use std::{
    collections::HashSet,
    sync::{Mutex, OnceLock, mpsc},
    time::Duration,
};
use tauri::{Manager, State};
use uuid::Uuid;

#[derive(Debug, Serialize)]
pub struct BusinessAlert {
    pub event_key: String,
    pub event_type: String,
    pub entity_id: String,
    pub occurrence_date: String,
    pub title: String,
    pub body: String,
    pub windows_tag: String,
    pub read_at: Option<String>,
    pub delivery_status: String,
}

pub fn list_business_alerts_internal(
    c: &Connection,
    today: &str,
) -> rusqlite::Result<Vec<BusinessAlert>> {
    let tx = c.unchecked_transaction()?;
    let mut alerts = vec![];
    {
        let mut stmt=tx.prepare("SELECT * FROM (SELECT 'LOW_STOCK',id,'',name,printf('%g %s left',stock_quantity,unit)
            FROM items WHERE track_stock=1 AND stock_quantity<=min_stock_alert
            AND NOT EXISTS(SELECT 1 FROM gst_items WHERE item_id=items.id AND is_service=1) LIMIT 200)
            UNION ALL
            SELECT * FROM (SELECT CASE WHEN due_date!='' AND substr(due_date,1,10)<?1 THEN 'PAYMENT_OVERDUE' ELSE 'PAYMENT_PENDING' END,
            id,substr(due_date,1,10),party_name,invoice_number||printf(' · %.2f outstanding',total_amount-paid_amount)
            FROM invoices WHERE invoice_type='SALE' AND status NOT IN ('CANCELLED','RETURNED') AND round(total_amount-paid_amount,2)>0
            ORDER BY due_date ASC LIMIT 200)
            UNION ALL
            SELECT * FROM (SELECT CASE WHEN s.next_due_date<?1 THEN 'SUPPLIER_OVERDUE' ELSE 'SUPPLIER_DUE' END,
            i.id,s.next_due_date,i.party_name,i.invoice_number||printf(' · %.2f payable',min(
            coalesce(s.installment_paise/100.0,i.total_amount-i.paid_amount),i.total_amount-i.paid_amount))
            FROM supplier_credit_schedules s JOIN invoices i ON i.id=s.invoice_id
            WHERE s.status='ACTIVE' AND s.next_due_date<=?1 AND i.status NOT IN ('RETURNED','CANCELLED')
            AND i.invoice_type='PURCHASE' AND round(i.total_amount-i.paid_amount,2)>0
            ORDER BY s.next_due_date ASC LIMIT 200)")?;
        let mut rows = stmt.query([today])?;
        while let Some(r) = rows.next()? {
            let kind: String = r.get(0)?;
            let entity: String = r.get(1)?;
            let due: String = r.get(2)?;
            let name: String = r.get(3)?;
            let detail: String = r.get(4)?;
            let key = format!("{kind}:{entity}:{due}");
            let occurrence = if due.is_empty() { today } else { &due };
            let tag = Uuid::new_v4().simple().to_string();
            tx.execute("INSERT INTO notification_events(event_key,event_type,entity_id,occurrence_date,delivery_status,windows_tag)
                VALUES(?,?,?,?,'PENDING',?) ON CONFLICT(event_key) DO UPDATE SET delivery_status='PENDING',
                occurrence_date=excluded.occurrence_date,windows_tag=excluded.windows_tag,notified_at=NULL,read_at=NULL,resolved_at=NULL
                WHERE resolved_at IS NOT NULL",params![key,kind,entity,occurrence,&tag[..16]])?;
            let (occurrence_date,windows_tag,read_at,delivery_status)=tx.query_row(
                "SELECT occurrence_date,coalesce(windows_tag,''),read_at,delivery_status FROM notification_events WHERE event_key=?",
                [&key],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?)))?;
            let title = match kind.as_str() {
                "LOW_STOCK" => "Low stock",
                "SUPPLIER_DUE" => "Supplier payment due",
                "SUPPLIER_OVERDUE" => "Supplier payment overdue",
                "PAYMENT_OVERDUE" => "Payment overdue",
                _ => "Payment pending",
            };
            alerts.push(BusinessAlert {
                event_key: key,
                event_type: kind,
                entity_id: entity,
                occurrence_date,
                title: title.into(),
                body: format!("{name} · {detail}"),
                windows_tag,
                read_at,
                delivery_status,
            });
        }
    }
    let active: HashSet<_> = alerts.iter().map(|a| &a.event_key).collect();
    let unresolved = tx
        .prepare("SELECT event_key FROM notification_events WHERE resolved_at IS NULL")?
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for key in unresolved {
        if !active.contains(&key) {
            tx.execute(
                "UPDATE notification_events SET resolved_at=CURRENT_TIMESTAMP WHERE event_key=?",
                [key],
            )?;
        }
    }
    tx.commit()?;
    Ok(alerts)
}

pub fn dispatch_internal(
    c: &Connection,
    today: &str,
    mut send: impl FnMut(&BusinessAlert) -> Result<(), String>,
) -> rusqlite::Result<usize> {
    c.execute(
        "UPDATE notification_events SET delivery_status='PENDING'
         WHERE delivery_status='SENDING' AND notified_at IS NOT NULL
           AND notified_at < datetime('now','-5 minutes')",
        [],
    )?;
    let mut delivered = 0;
    for alert in list_business_alerts_internal(c, today)? {
        if alert.read_at.is_some() || alert.delivery_status == "SENT" {
            continue;
        }
        // Claim before crossing the OS boundary. A retry reuses the same Windows tag.
        if c.execute("UPDATE notification_events SET delivery_status='SENDING',notified_at=CURRENT_TIMESTAMP WHERE event_key=?
            AND delivery_status IN ('PENDING','FAILED') AND resolved_at IS NULL AND read_at IS NULL",[&alert.event_key])?!=1{continue}
        match send(&alert) {
            Ok(()) => {
                c.execute("UPDATE notification_events SET delivery_status='SENT',notified_at=CURRENT_TIMESTAMP WHERE event_key=?",[&alert.event_key])?;
                delivered += 1;
            }
            Err(e) => {
                eprintln!("Windows notification failed: {e}");
                c.execute(
                    "UPDATE notification_events SET delivery_status='FAILED' WHERE event_key=?",
                    [&alert.event_key],
                )?;
            }
        }
    }
    Ok(delivered)
}

#[cfg(windows)]
fn show(a: &BusinessAlert) -> Result<(), String> {
    use windows::{
        Data::Xml::Dom::XmlDocument,
        UI::Notifications::{ToastNotification, ToastNotificationManager},
        Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
        core::HSTRING,
    };
    fn xml(s: &str) -> String {
        s.chars()
            .filter(|ch| !ch.is_control())
            .collect::<String>()
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    }
    // SAFETY: balance each successful initialization on this thread after dropping WinRT objects.
    let should_uninit = match unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
        Ok(()) => true,
        // RPC_E_CHANGED_MODE (0x80010106): thread already COM-initialized as STA; safe to proceed without uninit.
        Err(e) if e.code().0 == 0x80010106u32 as i32 => false,
        Err(e) => return Err(e.to_string()),
    };
    let result = (|| -> windows::core::Result<()> {
        let doc = XmlDocument::new()?;
        doc.LoadXml(&HSTRING::from(format!(r#"<toast><visual><binding template="ToastGeneric"><text>{}</text><text>{}</text></binding></visual></toast>"#,xml(&a.title),xml(&a.body))))?;
        let toast = ToastNotification::CreateToastNotification(&doc)?;
        toast.SetTag(&HSTRING::from(&a.windows_tag))?;
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from("com.lynterminal.app"))?
            .Show(&toast)
    })();
    if should_uninit {
        // SAFETY: this thread successfully called RoInitialize above.
        unsafe { RoUninitialize() };
    }
    result.map_err(|e| e.to_string())
}

fn access<T>(
    state: State<'_, Mutex<AppState>>,
    f: impl FnOnce(&Connection) -> rusqlite::Result<T>,
) -> Result<T, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let c = app.db.lock_conn().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&c)?;
    f(&c).map_err(|e| e.to_string())
}
#[tauri::command]
pub fn list_business_alerts(
    state: State<'_, Mutex<AppState>>,
) -> Result<Vec<BusinessAlert>, String> {
    access(state, |c| {
        list_business_alerts_internal(c, &Local::now().date_naive().to_string())
    })
}
#[tauri::command]
pub fn mark_alert_read(
    event_key: String,
    state: State<'_, Mutex<AppState>>,
) -> Result<bool, String> {
    access(state, |c| {
        Ok(c.execute("UPDATE notification_events SET read_at=coalesce(read_at,CURRENT_TIMESTAMP) WHERE event_key=?",[event_key])?==1)
    })
}
#[tauri::command]
pub fn dispatch_windows_notifications(state: State<'_, Mutex<AppState>>) -> Result<usize, String> {
    #[cfg(windows)]
    {
        let claimed = access(state.clone(), |c| {
            c.execute(
                "UPDATE notification_events SET delivery_status='PENDING'
                 WHERE delivery_status='SENDING' AND notified_at IS NOT NULL
                   AND notified_at < datetime('now','-5 minutes')",
                [],
            )?;
            let mut batch = Vec::new();
            for alert in list_business_alerts_internal(c, &Local::now().date_naive().to_string())? {
                if alert.read_at.is_some() || alert.delivery_status == "SENT" {
                    continue;
                }
                if c.execute(
                    "UPDATE notification_events SET delivery_status='SENDING',notified_at=CURRENT_TIMESTAMP
                     WHERE event_key=? AND delivery_status IN ('PENDING','FAILED') AND resolved_at IS NULL AND read_at IS NULL",
                    [&alert.event_key],
                )? == 1
                {
                    batch.push(alert);
                }
            }
            Ok(batch)
        })?;
        // Never hold AppState or SQLite mutexes while calling WinRT toast APIs.
        let mut delivered = 0;
        let mut outcomes = Vec::with_capacity(claimed.len());
        for alert in &claimed {
            match show(alert) {
                Ok(()) => {
                    delivered += 1;
                    outcomes.push((alert.event_key.clone(), true));
                }
                Err(e) => {
                    eprintln!("Windows notification failed: {e}");
                    outcomes.push((alert.event_key.clone(), false));
                }
            }
        }
        if !outcomes.is_empty() {
            access(state, |c| {
                for (key, ok) in outcomes {
                    if ok {
                        c.execute(
                            "UPDATE notification_events SET delivery_status='SENT',notified_at=CURRENT_TIMESTAMP WHERE event_key=?",
                            [key],
                        )?;
                    } else {
                        c.execute(
                            "UPDATE notification_events SET delivery_status='FAILED' WHERE event_key=?",
                            [key],
                        )?;
                    }
                }
                Ok(())
            })?;
        }
        Ok(delivered)
    }
    #[cfg(not(windows))]
    access(state, |_| Ok(0))
}

static WAKE: OnceLock<mpsc::SyncSender<()>> = OnceLock::new();
pub(crate) fn wake() {
    if let Some(sender) = WAKE.get() {
        let _ = sender.try_send(());
    }
}
pub(crate) fn start(app: tauri::AppHandle) {
    if !cfg!(windows) {
        return;
    }
    let (send, recv) = mpsc::sync_channel(1);
    if WAKE.set(send).is_err() {
        return;
    }
    std::thread::spawn(move || {
        loop {
            if let Err(e) = dispatch_windows_notifications(app.state()) {
                eprintln!("Business alert scan skipped: {e}");
            }
            if recv.recv_timeout(Duration::from_secs(60))
                == Err(mpsc::RecvTimeoutError::Disconnected)
            {
                break;
            }
        }
    });
}
