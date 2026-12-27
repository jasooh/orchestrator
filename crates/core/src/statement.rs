//! Reads the CSV files that RBC and CIBC give out. Account numbers stop here.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Bank {
    #[serde(rename = "RBC")]
    Rbc,
    #[serde(rename = "CIBC")]
    Cibc,
}

/// What one file says about one account.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Statement {
    pub bank: Bank,
    /// Such as "Visa" or "Chequing", if the file says.
    pub kind: Option<String>,
    pub rows: Vec<Row>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Row {
    pub day: NaiveDate,
    pub name: String,
    /// Negative if it was spent.
    pub cents: i64,
}

/// Why a file wasn't read. Never holds anything that is in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum Refused {
    Empty,
    /// Not a file of either bank, or its columns have changed.
    Unfamiliar,
    Date {
        line: usize,
    },
    Amount {
        line: usize,
    },
    /// In US dollars.
    Dollars {
        line: usize,
    },
}

const RBC: [&str; 8] = [
    "Account Type",
    "Account Number",
    "Transaction Date",
    "Cheque Number",
    "Description 1",
    "Description 2",
    "CAD$",
    "USD$",
];

/// All of it or nothing: a file that is only partly understood is refused.
pub fn read(file: &[u8]) -> Result<Vec<Statement>, Refused> {
    // Older files have accents in another encoding. Only names have any.
    let text = String::from_utf8_lossy(file);
    let mut lines = cells(text.trim_start_matches('\u{feff}')).ok_or(Refused::Unfamiliar)?;
    lines.retain(|(_, cells)| cells.iter().any(|c| !c.is_empty()));
    let Some((_, first)) = lines.first() else {
        return Err(Refused::Empty);
    };
    if first.iter().eq(RBC.iter()) {
        rbc(&lines[1..])
    } else if day(&first[0], "%Y-%m-%d").is_some() {
        cibc(&lines)
    } else {
        Err(Refused::Unfamiliar)
    }
}

type Lines = [(usize, Vec<String>)];

fn rbc(lines: &Lines) -> Result<Vec<Statement>, Refused> {
    // By account number, which goes no further than this.
    let mut all: Vec<(&str, Statement)> = vec![];
    for (line, cells) in lines {
        let line = *line;
        let [kind, number, date, _, name, more, cad, usd] = cells.as_slice() else {
            return Err(Refused::Unfamiliar);
        };
        let day = day(date, "%m/%d/%Y").ok_or(Refused::Date { line })?;
        if cad.is_empty() && !usd.is_empty() {
            return Err(Refused::Dollars { line });
        }
        let row = Row {
            day,
            name: words(&format!("{name} {more}")),
            cents: cents(cad).ok_or(Refused::Amount { line })?,
        };
        match all.iter_mut().find(|(n, _)| n == number) {
            Some((_, s)) => s.rows.push(row),
            None => all.push((
                number,
                Statement {
                    bank: Bank::Rbc,
                    kind: Some(kind.clone()).filter(|k| !k.is_empty()),
                    rows: vec![row],
                },
            )),
        }
    }
    if all.is_empty() {
        return Err(Refused::Empty);
    }
    Ok(all.into_iter().map(|(_, s)| s).collect())
}

fn cibc(lines: &Lines) -> Result<Vec<Statement>, Refused> {
    let mut rows = vec![];
    for (line, cells) in lines {
        let line = *line;
        let ([date, name, out, back] | [date, name, out, back, _]) = cells.as_slice() else {
            return Err(Refused::Unfamiliar);
        };
        let day = day(date, "%Y-%m-%d").ok_or(Refused::Date { line })?;
        let amount = |c| cents(c).filter(|c| *c >= 0).ok_or(Refused::Amount { line });
        let cents = match (out.is_empty(), back.is_empty()) {
            (false, true) => -amount(out)?,
            (true, false) => amount(back)?,
            _ => return Err(Refused::Amount { line }),
        };
        rows.push(Row {
            day,
            name: words(name),
            cents,
        });
    }
    Ok(vec![Statement {
        bank: Bank::Cibc,
        kind: None,
        rows,
    }])
}

fn day(text: &str, form: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(text, form).ok()
}

fn words(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// "1,180.00", "-43.18" or "20", without ever being a fraction.
pub(crate) fn cents(text: &str) -> Option<i64> {
    let (sign, text) = text.strip_prefix('-').map_or((1, text), |t| (-1, t));
    let (whole, part) = text.split_once('.').unwrap_or((text, "00"));
    let digits = |t: &str| t.bytes().all(|b| b.is_ascii_digit());
    let mut groups = whole.split(',');
    let first = groups.next()?;
    let grouped = !whole.contains(',') || first.len() <= 3;
    if first.is_empty() || !digits(first) || !grouped || !groups.all(|g| g.len() == 3 && digits(g)) {
        return None;
    }
    let part = match part.len() {
        1 | 2 if digits(part) => format!("{part:0<2}"),
        _ => return None,
    };
    let all: i64 = format!("{}{part}", whole.replace(',', "")).parse().ok()?;
    Some(sign * all)
}

/// The cells of each line, with its number. `None` if a quote never ends.
fn cells(text: &str) -> Option<Vec<(usize, Vec<String>)>> {
    let (mut all, mut line, mut cell) = (vec![], vec![], String::new());
    let (mut quoted, mut number, mut start) = (false, 1, 1);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                cell.push('"');
            }
            '"' => quoted = !quoted,
            ',' if !quoted => line.push(std::mem::take(&mut cell).trim().to_owned()),
            '\n' => {
                number += 1;
                if quoted {
                    cell.push(' ');
                    continue;
                }
                line.push(std::mem::take(&mut cell).trim().to_owned());
                all.push((start, std::mem::take(&mut line)));
                start = number;
            }
            c => cell.push(c),
        }
    }
    if !cell.is_empty() || !line.is_empty() {
        line.push(cell.trim().to_owned());
        all.push((start, line));
    }
    (!quoted).then_some(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADING: &str = "\"Account Type\",\"Account Number\",\"Transaction Date\",\"Cheque Number\",\"Description 1\",\"Description 2\",\"CAD$\",\"USD$\"\n";

    fn row(day: &str, name: &str, cents: i64) -> Row {
        Row {
            day: day.parse().unwrap(),
            name: name.into(),
            cents,
        }
    }

    #[test]
    fn rbc_has_a_heading_and_several_accounts() {
        let file = format!(
            "\u{feff}{HEADING}Chequing,00000-1111111,1/5/2027,,\"PAYROLL\",\"MADE UP, INC\",1250.00,\r\nVisa,4000111122223333,1/30/2027,,\"SOBEYS  #12\",,-43.18,\r\nVisa,4000111122223333,1/28/2027,,PAYMENT,,\"1,180.00\",\r\n\r\n"
        );
        let read = read(file.as_bytes()).unwrap();
        assert_eq!(read.len(), 2);
        assert_eq!((read[0].bank, read[0].kind.as_deref()), (Bank::Rbc, Some("Chequing")));
        assert_eq!(read[0].rows, [row("2027-01-05", "PAYROLL MADE UP, INC", 125_000)]);
        let card = [
            row("2027-01-30", "SOBEYS #12", -4318),
            row("2027-01-28", "PAYMENT", 118_000),
        ];
        assert_eq!(read[1].rows, card);
        // Not even a part of the number.
        let shown = format!("{read:?}{}", serde_json::to_string(&read).unwrap());
        assert!(!shown.contains("1111") && !shown.contains("3333"));
    }

    #[test]
    fn cibc_has_no_heading() {
        let file = "2027-01-26,\"GRT, KITCHENER\",3.50,,4000********2222\n2027-01-15,PAYMENT THANK YOU,,50.00,4000********2222\n";
        let read_card = read(file.as_bytes()).unwrap();
        assert_eq!(read_card.len(), 1);
        assert_eq!((read_card[0].bank, read_card[0].kind.as_deref()), (Bank::Cibc, None));
        let rows = [
            row("2027-01-26", "GRT, KITCHENER", -350),
            row("2027-01-15", "PAYMENT THANK YOU", 5000),
        ];
        assert_eq!(read_card[0].rows, rows);
        // The one for a chequing account has no last column.
        let chequing = read(b"2027-01-26,E-TRANSFER,20,\n").unwrap();
        assert_eq!(chequing[0].rows, [row("2027-01-26", "E-TRANSFER", -2000)]);
    }

    #[test]
    fn what_it_does_not_know_is_refused() {
        let rbc = |line: &str| read(format!("{HEADING}{line}\n").as_bytes());
        assert_eq!(read(b""), Err(Refused::Empty));
        assert_eq!(read(HEADING.as_bytes()), Err(Refused::Empty));
        assert_eq!(read(b"%PDF-1.7\n\xff\xfe"), Err(Refused::Unfamiliar));
        assert_eq!(
            read(b"Date,Payee,Amount\n2027-01-01,Shop,3\n"),
            Err(Refused::Unfamiliar)
        );
        assert_eq!(
            rbc("Visa,1,1/5/2027,,SHOP,,-3.00"),
            Err(Refused::Unfamiliar),
            "a column short"
        );
        assert_eq!(rbc("Visa,1,13/5/2027,,SHOP,,-3.00,"), Err(Refused::Date { line: 2 }));
        assert_eq!(rbc("Visa,1,1/5/2027,,SHOP,,,"), Err(Refused::Amount { line: 2 }));
        assert_eq!(rbc("Visa,1,1/5/2027,,SHOP,,,-3.00"), Err(Refused::Dollars { line: 2 }));
        for bad in ["3.005", "1.2.3", "abc", "1,18", "99999999999999999999", "-", "."] {
            let line = format!("Visa,1,1/5/2027,,SHOP,,\"{bad}\",");
            assert_eq!(rbc(&line), Err(Refused::Amount { line: 2 }), "{bad}");
        }
        for (cells, why) in [
            ("3.00,4.00", Refused::Amount { line: 2 }),
            (",", Refused::Amount { line: 2 }),
            ("-3.00,", Refused::Amount { line: 2 }),
        ] {
            let file = format!("2027-01-26,GRT,3.50,\n2027-01-26,GRT,{cells}\n");
            assert_eq!(read(file.as_bytes()), Err(why), "{cells}");
        }
        assert_eq!(
            read(b"2027-01-26,GRT,3.50,\n2027-02-30,GRT,3.50,\n"),
            Err(Refused::Date { line: 2 })
        );
        // Nothing of the file is in the reason.
        assert!(!format!("{:?}", rbc("Visa,1,1/5/2027,,SHOP,,abc,")).contains("abc"));
    }

    #[test]
    fn a_quote_that_never_ends_is_refused() {
        let file = "2027-01-26,\"GRT,3.50,\n2027-01-27,GRT,3.50,\n";
        assert_eq!(read(file.as_bytes()), Err(Refused::Unfamiliar));
        let quoted = read(b"2027-01-26,\"JOE\"\"S\",3.50,\n").unwrap();
        assert_eq!(quoted[0].rows[0].name, "JOE\"S");
    }
}
