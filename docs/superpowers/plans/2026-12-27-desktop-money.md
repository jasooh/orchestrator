# Desktop: Money Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans. Steps use checkbox syntax.

**Goal:** The Money screen: Overview, Plan, Savings, Debt, Bills, statement import, terms and the lock.

**Architecture:** Three core modules without a screen or a clock of their own: `statement` reads a bank file, `money` keeps accounts, transactions, bills, goals and terms, `budget` works out every figure from them. Money never travels in `saved`: its commands refuse while it is locked.

**Tech Stack:** as the base. Graphs are drawn as SVG.

**Spec:** `docs/superpowers/specs/2026-12-27-planner-design.md`, sections 9 and 10. **Mockups:** `docs/mockups/{Money,Plan,Savings,Debt,Term,Import,Lock}-laptop.png`

## Global Constraints

- Whole cents (`i64`), never a float. Money spent is negative
- Bank files are read in memory, never copied, logged or synced. Account numbers are dropped while reading
- An unfamiliar file is refused with a reason, never half read
- No amounts on Today, School or Calendar. Alerts say "Bill due"
- Red only for problems and above average

## Review Focus

1. The same file twice, or two that overlap, adds nothing, and two equal purchases on one day both stay (Task 2)
2. A bank changes its columns: refused, nothing saved (Task 1)
3. Interest that is more than the payment: says so instead of counting for ever (Task 3)
4. A month without the 31st, and a payday on a weekend (Task 3)
5. Asking for figures while locked gives nothing, also straight after waking (Task 4)

### Task 1: Read bank files
**Files:** `crates/core/src/statement.rs`
**Interfaces:** Produces `read(bytes: &[u8]) -> Result<Vec<Statement>, Refused>`; `Statement { bank: Bank, kind: Option<String>, last: Option<String>, rows: Vec<Row> }`, `Row { day, name, cents }`
- [ ] RBC with its heading, one statement for each account; CIBC without one; quotes, commas in names, BOM, Windows line ends
- [ ] Refused with the line number: other columns, bad date, bad amount, both or neither of debit and credit, USD
- [ ] No account number comes out, also not through `Debug`

### Task 2: Accounts, transactions and categories
**Files:** `crates/core/src/money.rs`
**Interfaces:** Produces `preview`, `import`, `categorize`, `add_spending`, `accounts`, `bills`, `goals`, `terms`
- [ ] Twice adds nothing; equal purchases stay; card payments are transfers; quick entries match within 3 days; unclear ones are asked about; rules learn from corrections; repeating charges are suggested

### Task 3: Figures
**Files:** `crates/core/src/budget.rs`
**Interfaces:** Produces `left_to_spend`, `forecast`, `payday`, `term_plan`, `payoff`, `goal_share`
- [ ] The payday order of the spec; study terms in a row; shortfall in each earlier term; payoff by highest rate; never-ending debt

### Task 4: Lock
**Files:** `src-tauri/src/lock.rs`, `src/screens/Money.tsx`
- [ ] PIN stored only as a slow hash, waits longer after wrong ones, locks after 1 minute away; Touch ID on the Mac only, and tried by the user

### Task 5: Overview, Bills and import screens
### Task 6: Plan, Savings and Debt screens
### Task 7: New term
### Task 8: Calendar filter, "Bill due" alerts, Settings, layout tests at three sizes
Each: tests of the screen first, then built to match its mockup.
