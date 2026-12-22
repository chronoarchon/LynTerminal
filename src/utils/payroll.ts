import type { Employee, SalaryPayment } from "../types";

export function monthlyBasePay(employee: Pick<Employee, "salary_type" | "monthly_salary">): number {
  const salaryType = employee.salary_type.trim().toUpperCase();
  const factor = salaryType === "DAILY" ? 26 : salaryType === "WEEKLY" ? 52 / 12 : salaryType === "HOURLY" ? 208 : 1;
  return Math.round(employee.monthly_salary * factor * 100) / 100;
}

export function payrollSummary(employees: Employee[], vouchers: SalaryPayment[], month: string) {
  const active = employees.filter((employee) => employee.status === "ACTIVE");
  const entries = vouchers.filter((voucher) => voucher.for_month === month && active.some((employee) => employee.id === voucher.employee_id));
  const base = active.reduce((sum, employee) => sum + monthlyBasePay(employee), 0);
  const deductions = entries.reduce((sum, voucher) => sum + voucher.deductions, 0);
  const bonus = entries.reduce((sum, voucher) => sum + voucher.bonus, 0);
  const paid = entries.reduce((sum, voucher) => sum + voucher.amount, 0);
  return { active: active.length, base, deductions, bonus, paid, netPayable: Math.max(0, Math.round((base + bonus - deductions - paid) * 100) / 100) };
}
