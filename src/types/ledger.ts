import type { InvoiceDetail, InvoiceItem } from "./index";
import type { GstInvoiceRecord, GstInvoiceItemRecord } from "../modules/india_gst/gstTypes";

export interface LedgerInvoice extends InvoiceDetail {
  revision: number;
  supplier_bill_no: string | null;
  previous_due_paise: number;
  cash_paid_amount: number;
  credit_adjusted_amount: number;
  balance_due: number;
  return_of_invoice_id: string | null;
  party_snapshot_json: string | null;
  updated_at: string | null;
  gst_info?: GstInvoiceRecord | null;
  gst_items?: GstInvoiceItemRecord[];
  items: (InvoiceItem & { source_invoice_item_id: string | null; returnable_qty: number })[];
}

export interface ScheduleInput {
  frequency: "DAILY" | "EVERY_3_DAYS" | "WEEKLY" | "MONTHLY" | "CUSTOM" | "ONCE";
  first_due_date: string;
  interval_days?: number | null;
  installment_paise?: number | null;
  anchor_day?: number | null;
}

export interface SupplierSchedule extends ScheduleInput {
  id: string;
  invoice_id: string;
  party_id: string;
  next_due_date: string;
  status: string;
  balance_due: number;
}

export interface MutationLine {
  id?: string;
  item_id?: string | null;
  item_name: string;
  unit: string;
  quantity: number;
  unit_price: number;
  discount_percent: number;
  tax_rate: number;
  cess_rate?: number;
  hsn_code?: string;
  is_additional_charge?: boolean;
  sale_price?: number;
}

export interface InvoiceMutation {
  invoice_type: "SALE" | "PURCHASE";
  invoice_id?: string;
  revision?: number;
  party_id?: string | null;
  party_name: string;
  invoice_date: string;
  due_date: string;
  items: MutationLine[];
  discount_percent?: number;
  discount_amount?: number;
  tax_mode: string;
  tax_preset: string;
  is_interstate?: boolean;
  is_reverse_charge?: boolean;
  customer_gstin?: string;
  pos_state_code?: string;
  pos_state_name?: string;
  place_of_supply?: string;
  round_off?: number;
  notes: string;
  reference?: string | null;
  supplier_bill_no?: string | null;
  schedule?: ScheduleInput;
  paid_amount: number;
  payment_method: string;
  bank_account_id?: string | null;
  previous_invoice_ids?: string[];
  opening_due_paise?: number;
  advance_paise?: number;
  idempotency_key: string;
  expected_inventory?: {
    item_id: string;
    stock_before: number;
    cost_before_paise: number;
    sale_before_paise: number;
  }[];
}

export interface MutationPreview {
  changes: {
    item_id: string;
    stock_before: number;
    stock_after: number;
    cost_before_paise: number;
    cost_after_paise: number;
    sale_before_paise: number;
    sale_after_paise: number;
  }[];
  subtotal: number;
  discount_amount: number;
  tax_amount: number;
  total_amount: number;
  gst_info: GstInvoiceRecord;
  gst_items: GstInvoiceItemRecord[];
  previous_due_paise: number;
}

export interface PartialReturn {
  invoice_id: string;
  reason?: string;
  idempotency_key: string;
  items: { source_invoice_item_id: string; quantity: number }[];
  refund_method?: string;
}

export interface BusinessAlert {
  event_key: string;
  event_type: string;
  entity_id: string;
  occurrence_date: string;
  title: string;
  body: string;
  windows_tag: string;
  read_at: string | null;
  delivery_status: string;
}
