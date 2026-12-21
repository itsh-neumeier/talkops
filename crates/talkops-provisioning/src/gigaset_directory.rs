//! Corporate XML directory of Gigaset DECT bases: the server side of the
//! "Gigaset Phonebook Search" protocol, version 1.4.02 (`get_list`, type
//! `pb`). The base sends one request for each page, search and caller lookup.
//!
//! [`central_book`] renders the same entries as a file for the central phone
//! book, which the base downloads once a day and stores itself (ADR 0059).

use std::cmp::Ordering;

use crate::phonebook::esc;

/// Number fields of the protocol that TalkOps fills or searches.
const NUMBER_KEYS: [&str; 5] = ["in", "bp", "mb", "hm", "sip"];
/// Search fields that match the name of an entry.
const NAME_KEYS: [&str; 4] = ["ln", "fn", "nn", "cpn"];
/// Search fields of the protocol without TalkOps data.
const OTHER_KEYS: [&str; 7] = ["ct", "st", "nr", "zc", "fx", "em", "co"];
/// `limit` includes the HTTP header, also that of a reverse proxy.
const HEADER_RESERVE: usize = 1024;
const MAX_COUNT: usize = 100;

/// One directory entry.
#[derive(Debug, Clone)]
pub struct Row {
    pub name: String,
    pub first_name: String,
    pub last_name: String,
    pub company: String,
    pub numbers: Vec<Number>,
}

impl Row {
    fn field(&self, key: &str) -> &str {
        match key {
            "fn" => &self.first_name,
            "ln" if self.first_name.is_empty() && self.last_name.is_empty() => &self.name,
            "ln" => &self.last_name,
            "cpn" => &self.company,
            _ => &self.name,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Number {
    /// `in` (extension), `bp` (office), `mb` (mobile) or `hm` (other).
    pub key: &'static str,
    /// Number to dial. An extension has the prefix `**`.
    pub dial: String,
}

/// Decodes a raw query string. Requests use ISO-8859-1, newer firmware may
/// use UTF-8: bytes that are not valid UTF-8 are read as ISO-8859-1.
pub fn parse_query(raw: &str) -> Vec<(String, String)> {
    raw.split('&')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let (key, value) = part.split_once('=').unwrap_or((part, ""));
            (decode(key), decode(value))
        })
        .collect()
}

fn decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: Option<&u8>| b.and_then(|b| (*b as char).to_digit(16));
        match (bytes[i], hex(bytes.get(i + 1)), hex(bytes.get(i + 2))) {
            (b'%', Some(high), Some(low)) => {
                out.push((high * 16 + low) as u8);
                i += 3;
                continue;
            }
            (b'+', _, _) => out.push(b' '),
            (b, _, _) => out.push(b),
        }
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|e| e.as_bytes().iter().map(|b| *b as char).collect())
}

/// Lowercase without the usual accents, for search and sort order.
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars().flat_map(char::to_lowercase) {
        match c {
            'ä' | 'à' | 'á' | 'â' | 'ã' | 'å' => out.push('a'),
            'ç' => out.push('c'),
            'è' | 'é' | 'ê' | 'ë' => out.push('e'),
            'ì' | 'í' | 'î' | 'ï' => out.push('i'),
            'ñ' => out.push('n'),
            'ö' | 'ò' | 'ó' | 'ô' | 'õ' | 'ø' => out.push('o'),
            'ü' | 'ù' | 'ú' | 'û' => out.push('u'),
            'ß' => out.push_str("ss"),
            c => out.push(c),
        }
    }
    out
}

/// Matches the whole text; `*` stands for any characters.
fn glob(pattern: &str, text: &str) -> bool {
    let (p, t): (Vec<char>, Vec<char>) = (pattern.chars().collect(), text.chars().collect());
    let (mut pi, mut ti) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while ti < t.len() {
        if p.get(pi) == Some(&'*') {
            star = Some((pi, ti));
            pi += 1;
        } else if p.get(pi) == Some(&t[ti]) {
            pi += 1;
            ti += 1;
        } else if let Some((star_pi, star_ti)) = star {
            pi = star_pi + 1;
            ti = star_ti + 1;
            star = Some((star_pi, ti));
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|c| *c == '*')
}

/// `Mei*` also matches a word in a compound surname, such as `von Meier`.
fn name_matches(pattern: &str, name: &str) -> bool {
    let name = fold(name);
    let mut start = true;
    name.char_indices().any(|(i, c)| {
        let word_start = start && c.is_alphanumeric();
        start = !c.is_alphanumeric();
        (i == 0 || word_start) && glob(pattern, name[i..].trim_end_matches(')'))
    })
}

fn number_matches(
    pattern: &str,
    number: &Number,
    normalize: &dyn Fn(&str) -> Option<String>,
    exact: bool,
) -> bool {
    let pattern: String = pattern
        .chars()
        .filter(|c| c.is_ascii_digit() || matches!(c, '*' | '+' | '#'))
        .collect();
    if pattern.is_empty() {
        return false;
    }
    // Caller lookup is an exact number, not a wildcard search. In particular,
    // voicemail *97 must never match extension **97 (or any number ending 97).
    if exact && (pattern.contains('*') || pattern.contains('#')) {
        return pattern == number.dial;
    }
    if let Some(extension) = number.dial.strip_prefix("**") {
        if exact {
            return pattern == extension;
        }
        if let Some(pattern) = pattern.strip_prefix("**") {
            return glob(pattern, extension);
        }
        return glob(&pattern, extension) || pattern == number.dial;
    }
    if exact {
        return pattern == number.dial
            || normalize(&pattern)
                .zip(normalize(&number.dial))
                .is_some_and(|(a, b)| a == b);
    }
    if glob(&pattern, &number.dial) {
        return true;
    }
    let Some(stored) = normalize(&number.dial) else {
        return false;
    };
    glob(&pattern, &stored)
        || !pattern.contains('*') && normalize(&pattern).is_some_and(|wanted| wanted == stored)
}

fn error(id: u8, message: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<error response=\"get_list\" type=\"pb\">\
         <errorid>{id}</errorid><message>{message}</message></error>\n"
    )
}

/// Answers one request. `normalize` converts a number to E.164.
pub fn respond(
    query: &[(String, String)],
    rows: &[Row],
    normalize: &dyn Fn(&str) -> Option<String>,
) -> String {
    let get = |key: &str| {
        query
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.trim())
            .filter(|v| !v.is_empty())
    };
    if get("command") != Some("get_list") {
        return error(2, "unknown command");
    }
    if get("type") != Some("pb") {
        return error(6, "directory type not available");
    }
    let number = |key: &str| get(key).and_then(|v| v.parse::<i64>().ok());
    let (first, last) = (number("first"), number("last"));
    if first.is_some() && last.is_some() {
        return error(4, "first and last given");
    }
    // A search field without a value or with `*` only asks for the field.
    let criterion = |key: &str| {
        get(key)
            .filter(|v| v.chars().any(|c| c != '*'))
            .map(|v| fold(&v.chars().take(64).collect::<String>()))
    };
    let names: Vec<(&str, String)> = NAME_KEYS
        .iter()
        .filter_map(|k| criterion(k).map(|p| (*k, p)))
        .collect();
    let numbers: Vec<String> = NUMBER_KEYS.iter().filter_map(|k| criterion(k)).collect();
    let no_data = OTHER_KEYS.iter().any(|k| criterion(k).is_some());
    let exact = get("reqsrc") == Some("auto");

    let mut found: Vec<&Row> = rows
        .iter()
        .filter(|row| {
            !no_data
                && (!exact || !numbers.is_empty())
                && !row.numbers.is_empty()
                && names.iter().all(|(key, p)| name_matches(p, row.field(key)))
                && numbers.iter().all(|p| {
                    row.numbers
                        .iter()
                        .any(|n| number_matches(p, n, normalize, exact))
                })
        })
        .collect();
    found.sort_by(|a, b| {
        match (fold(a.field("ln")), fold(a.field("fn")))
            .cmp(&(fold(b.field("ln")), fold(b.field("fn"))))
        {
            Ordering::Equal => a.name.cmp(&b.name),
            order => order,
        }
    });

    let total = found.len();
    let count = number("count").map_or(16, |c| c.clamp(1, MAX_COUNT as i64) as usize);
    // The window [start, end) and the end that stays when `limit` cuts it.
    let (start, end, keep_end) = match last {
        Some(last) => {
            let end = usize::try_from(last).map_or(total, |last| last.min(total));
            (end.saturating_sub(count), end, true)
        }
        None => {
            let start = usize::try_from(first.unwrap_or(1).max(1) - 1)
                .unwrap_or(total)
                .min(total);
            (start, (start + count).min(total), false)
        }
    };
    let budget = number("limit")
        .map_or(8192, |l| l.clamp(1024, 65536) as usize)
        .saturating_sub(HEADER_RESERVE)
        .max(512)
        - 200;
    let wants = |key: &str| query.iter().any(|(k, _)| k == key);
    let render = |row: &Row| {
        let mut out = String::from("<entry>");
        // Gigaset replaces the visible caller number with a resolved directory
        // name. Include the matched number in automatic lookup only. Manual
        // browsing keeps the separate first/last-name fields unchanged.
        let matched = exact
            .then(|| {
                numbers.iter().find_map(|pattern| {
                    row.numbers
                        .iter()
                        .find(|n| number_matches(pattern, n, normalize, true))
                })
            })
            .flatten();
        let last_name = match matched {
            Some(number) if !row.name.contains(&number.dial) => {
                format!("{} ({})", row.field("ln"), number.dial)
            }
            _ => row.field("ln").to_owned(),
        };
        out.push_str(&format!("<ln>{}</ln>", esc(&last_name)));
        if wants("fn") {
            out.push_str(&format!("<fn>{}</fn>", esc(row.field("fn"))));
        }
        if wants("cpn") {
            out.push_str(&format!("<cpn>{}</cpn>", esc(row.field("cpn"))));
        }
        for n in row.numbers.iter().filter(|n| wants(n.key)) {
            out.push_str(&format!("<{0}>{1}</{0}>", n.key, esc(&n.dial)));
        }
        out.push_str("</entry>\n");
        out
    };
    let mut entries: Vec<String> = Vec::new();
    let mut size = 0;
    let mut window: Vec<&&Row> = found[start..end].iter().collect();
    if keep_end {
        window.reverse();
    }
    for row in window {
        let entry = render(row);
        if size + entry.len() > budget && !entries.is_empty() {
            break;
        }
        size += entry.len();
        entries.push(entry);
    }
    let (from, to) = match (entries.len(), keep_end) {
        (0, _) => (0, 0),
        (n, true) => (end - n + 1, end),
        (n, false) => (start + 1, start + n),
    };
    if keep_end {
        entries.reverse();
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <list response=\"get_list\" type=\"pb\" total=\"{total}\" first=\"{from}\" last=\"{to}\">\n{}</list>\n",
        entries.concat()
    )
}

/// Limits of the central phone book on N610, N670, N770 and N870 (Gigaset
/// PRO wiki, "FAQ - Central phone-book").
pub const CENTRAL_MAX_ENTRIES: usize = 2000;
const CENTRAL_MAX_BYTES: usize = 2 * 1024 * 1024;

/// The central phone book file and the number of entries that did not fit.
/// Earlier rows have priority. The result is sorted by surname.
pub fn central_book(rows: &[Row]) -> (String, usize) {
    const HEAD: &str =
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!DOCTYPE LocalDirectory>\n<list>\n";
    const TAIL: &str = "</list>\n";
    let mut entries: Vec<((String, String), String)> = Vec::new();
    let mut size = HEAD.len() + TAIL.len();
    let mut dropped = 0;
    for row in rows.iter().filter(|row| !row.numbers.is_empty()) {
        // The base sorts by surname: an entry without one uses its other name.
        let (surname, name) = match (row.last_name.as_str(), row.first_name.as_str()) {
            ("", "") => (row.name.as_str(), ""),
            ("", first) => (first, ""),
            names => names,
        };
        let number = |keys: &[&str]| {
            row.numbers
                .iter()
                .find(|n| keys.contains(&n.key))
                .map(|n| esc(&n.dial))
                .unwrap_or_default()
        };
        let entry = format!(
            "<entry surname=\"{}\" name=\"{}\" office1=\"{}\" office2=\"\" \
             mobile1=\"{}\" mobile2=\"\" home1=\"{}\" home2=\"\"/>\n",
            esc(surname),
            esc(name),
            number(&["in", "bp"]),
            number(&["mb"]),
            number(&["hm"]),
        );
        if entries.len() == CENTRAL_MAX_ENTRIES || size + entry.len() > CENTRAL_MAX_BYTES {
            dropped += 1;
            continue;
        }
        size += entry.len();
        entries.push(((fold(surname), fold(name)), entry));
    }
    entries.sort();
    let mut out = String::with_capacity(size);
    out.push_str(HEAD);
    out.extend(entries.iter().map(|(_, entry)| entry.as_str()));
    out.push_str(TAIL);
    (out, dropped)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str, numbers: &[(&'static str, &str)]) -> Row {
        Row {
            name: name.into(),
            first_name: String::new(),
            last_name: String::new(),
            company: String::new(),
            numbers: numbers
                .iter()
                .map(|(key, dial)| Number {
                    key,
                    dial: (*dial).into(),
                })
                .collect(),
        }
    }
    fn rows() -> Vec<Row> {
        vec![
            row("Zoe Müller", &[("mb", "01711234567")]),
            row(
                "Max Meier (Meier & Co)",
                &[("bp", "089555123"), ("hm", "0043123456")],
            ),
            row("Ämter", &[("bp", "115")]),
            row("Reception", &[("in", "**201")]),
            row("No number", &[]),
        ]
    }
    fn normalize(n: &str) -> Option<String> {
        if let Some(rest) = n.strip_prefix("00") {
            return Some(format!("+{rest}"));
        }
        if n.starts_with('+') {
            return Some(n.into());
        }
        Some(match n.strip_prefix('0') {
            Some(rest) => format!("+49{rest}"),
            None => format!("+4989{n}"),
        })
    }
    /// The request from the Gigaset documentation with other criteria.
    fn ask(changes: &str) -> String {
        let query = format!(
            "command=get%5flist&type=pb&{changes}&ct=%2a&st=%2a&fx=%2a&nr=%2a&sip=%2a&zc=%2a\
             &em=%2a&lang=2&mac=7C2F80E0D6D7"
        );
        respond(&parse_query(&query), &rows(), &normalize)
    }
    const FIELDS: &str = "fn=%2a&hm=%2a&mb=%2a&in=%2a&bp=%2a&first=1&count=16&reqsrc=user";
    fn names(body: &str) -> Vec<String> {
        let doc = roxmltree::Document::parse(body).unwrap();
        doc.descendants()
            .filter(|n| n.has_tag_name("ln"))
            .map(|n| n.text().unwrap().to_owned())
            .collect()
    }
    fn attributes(body: &str) -> [String; 3] {
        let doc = roxmltree::Document::parse(body).unwrap();
        ["total", "first", "last"].map(|a| doc.root_element().attribute(a).unwrap().to_owned())
    }

    #[test]
    fn lists_every_entry_sorted_without_accents() {
        let body = ask(&format!("ln=%2a&{FIELDS}"));
        assert_eq!(
            names(&body),
            ["Ämter", "Max Meier (Meier & Co)", "Reception", "Zoe Müller"]
        );
        assert_eq!(attributes(&body), ["4", "1", "4"]);
        assert!(body.contains("<in>**201</in>"));
        assert!(body.contains("<bp>089555123</bp><hm>0043123456</hm>"));
    }

    #[test]
    fn separates_name_searches_and_sorts_by_surname() {
        let rows = vec![
            Row {
                name: "Zoe Müller".into(),
                first_name: "Zoe".into(),
                last_name: "Müller".into(),
                company: "Müller & <Co>".into(),
                numbers: vec![Number {
                    key: "mb",
                    dial: "0171".into(),
                }],
            },
            Row {
                name: "Anna Zweig".into(),
                first_name: "Anna".into(),
                last_name: "Zweig".into(),
                company: String::new(),
                numbers: vec![Number {
                    key: "bp",
                    dial: "089".into(),
                }],
            },
        ];
        let ask = |q: &str| {
            respond(
                &parse_query(&format!("command=get_list&type=pb&{q}")),
                &rows,
                &normalize,
            )
        };
        let body = ask("ln=*&fn=*&cpn=*&mb=*&bp=*");
        assert_eq!(names(&body), ["Müller", "Zweig"]);
        assert!(body.contains("<ln>Müller</ln><fn>Zoe</fn><cpn>Müller &amp; &lt;Co&gt;</cpn>"));
        assert_eq!(names(&ask("ln=Mu*&fn=Zo*")), ["Müller"]);
        assert!(names(&ask("ln=Zo*")).is_empty());
        assert!(names(&ask("fn=Mu*")).is_empty());
        assert_eq!(names(&ask("cpn=Mu*")), ["Müller"]);
        let lookup = ask("ln=*&fn=*&hm=0171&reqsrc=auto");
        assert!(lookup.contains("<ln>Müller (0171)</ln><fn>Zoe</fn>"));
    }

    #[test]
    fn searches_names_in_latin1_and_utf8() {
        // M%FC = "Mü" in ISO-8859-1, M%C3%BC in UTF-8.
        for pattern in ["M%FC%2a", "M%C3%BC%2a", "mu%2a", "M%fcller", "zoe%2a"] {
            assert_eq!(
                names(&ask(&format!("ln={pattern}&{FIELDS}"))),
                ["Zoe Müller"],
                "{pattern}"
            );
        }
        assert_eq!(names(&ask(&format!("ln=Mei%2a&{FIELDS}"))).len(), 1);
        // No wildcard: exact word only.
        assert!(names(&ask(&format!("ln=Mei&{FIELDS}"))).is_empty());
        let none = ask(&format!("ln=xyz%2a&{FIELDS}"));
        assert_eq!(attributes(&none), ["0", "0", "0"]);
    }

    #[test]
    fn looks_up_callers_in_any_number_format() {
        for number in ["01711234567", "00491711234567", "%2b491711234567"] {
            let body = ask(&format!(
                "ln=%2a&fn=%2a&hm={number}&mb=%2a&in=%2a&bp=%2a&first=1&count=1&reqsrc=auto"
            ));
            assert_eq!(names(&body), ["Zoe Müller (01711234567)"], "{number}");
        }
        let body = ask("ln=%2a&hm=201&mb=%2a&in=%2a&bp=%2a&first=1&count=1&reqsrc=auto");
        assert_eq!(names(&body), ["Reception (**201)"]);
        // 089 201 is an outside number, not extension 201.
        let body = ask("ln=%2a&hm=089201&mb=%2a&in=%2a&bp=%2a&first=1&count=1&reqsrc=auto");
        assert!(names(&body).is_empty());
        let body = ask("ln=%2a&hm=%2a&mb=0171%2a&in=%2a&bp=%2a&first=1&count=5");
        assert_eq!(names(&body), ["Zoe Müller"]);
    }

    #[test]
    fn caller_lookup_keeps_feature_codes_distinct_from_extensions() {
        let rows = vec![
            row("Erika Muster", &[("in", "**97")]),
            row("Another extension", &[("in", "**197")]),
            row("Voicemail", &[("in", "*97")]),
        ];
        let ask = |number: &str| {
            respond(
                &parse_query(&format!(
                    "command=get_list&type=pb&ln=*&fn=*&hm={number}&reqsrc=auto"
                )),
                &rows,
                &normalize,
            )
        };
        assert_eq!(names(&ask("%2a97")), ["Voicemail (*97)"]);
        assert_eq!(names(&ask("%2a%2a97")), ["Erika Muster (**97)"]);
        assert_eq!(names(&ask("97")), ["Erika Muster (**97)"]);
        assert!(names(&ask("%2a98")).is_empty());
    }

    #[test]
    fn caller_number_is_visible_without_changing_manual_names_or_dial_targets() {
        let rows = vec![Row {
            name: "Gertrud Zweig".into(),
            first_name: "Gertrud".into(),
            last_name: "Zweig".into(),
            company: String::new(),
            numbers: vec![
                Number {
                    key: "bp",
                    dial: "040123456".into(),
                },
                Number {
                    key: "mb",
                    dial: "01711234567".into(),
                },
            ],
        }];
        let ask = |query: &str| {
            respond(
                &parse_query(&format!("command=get_list&type=pb&ln=*&fn=*&bp=*&{query}")),
                &rows,
                &normalize,
            )
        };
        let incoming = ask("hm=01711234567&reqsrc=auto");
        assert!(
            incoming.contains("<ln>Zweig (01711234567)</ln><fn>Gertrud</fn>"),
            "{incoming}"
        );
        assert!(!incoming.contains("Zweig (040123456)"));
        let manual = ask("hm=*&mb=*");
        assert!(manual.contains("<ln>Zweig</ln><fn>Gertrud</fn>"));
        assert!(manual.contains("<bp>040123456</bp><mb>01711234567</mb>"));
        assert!(ask("hm=*&mb=*&reqsrc=auto").contains("total=\"0\""));
    }

    #[test]
    fn pages_forward_and_backward_within_the_limit() {
        let body = ask("ln=%2a&hm=%2a&first=2&count=2");
        assert_eq!(attributes(&body), ["4", "2", "3"]);
        // Number fields that are not in the request stay out.
        assert!(!body.contains("<bp>"));
        assert_eq!(
            attributes(&ask("ln=%2a&hm=%2a&last=-1&count=3")),
            ["4", "2", "4"]
        );
        assert_eq!(
            attributes(&ask("ln=%2a&hm=%2a&last=2&count=16")),
            ["4", "1", "2"]
        );
        assert_eq!(
            attributes(&ask("ln=%2a&hm=%2a&first=99&count=2")),
            ["4", "0", "0"]
        );
        let many: Vec<Row> = (0..200)
            .map(|i| row(&format!("Person {i:03}"), &[("hm", "0891234567")]))
            .collect();
        let ask = |window: &str| {
            let query = format!("command=get_list&type=pb&ln=*&hm=*&limit=2048&{window}");
            respond(&parse_query(&query), &many, &normalize)
        };
        let body = ask("first=1&count=100");
        assert!(body.len() <= 1024, "{}", body.len());
        assert_eq!(attributes(&body)[1], "1");
        // The far end is cut: the last item stays.
        let body = ask("last=-1&count=100");
        assert_eq!(attributes(&body)[2], "200");
        assert!(names(&body).ends_with(&["Person 199".to_owned()]));
    }

    #[test]
    fn central_book_has_the_documented_format() {
        let mut rows = rows();
        rows.push(Row {
            name: "Anna Österreicher".into(),
            first_name: "Anna".into(),
            last_name: "Österreicher".into(),
            company: String::new(),
            numbers: vec![Number {
                key: "mb",
                dial: "0172".into(),
            }],
        });
        let (body, dropped) = central_book(&rows);
        assert_eq!(dropped, 0);
        assert!(body.starts_with("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!DOCTYPE"));
        let options = roxmltree::ParsingOptions {
            allow_dtd: true,
            ..Default::default()
        };
        let doc = roxmltree::Document::parse_with_options(&body, options).unwrap();
        assert!(doc.root_element().has_tag_name("list"));
        let entries: Vec<_> = doc
            .descendants()
            .filter(|n| n.has_tag_name("entry"))
            .collect();
        let all = |key: &str| {
            entries
                .iter()
                .map(|e| e.attribute(key).unwrap())
                .collect::<Vec<_>>()
        };
        // Sorted without accents; the entry without a number is left out.
        assert_eq!(
            all("surname"),
            [
                "Ämter",
                "Max Meier (Meier & Co)",
                "Österreicher",
                "Reception",
                "Zoe Müller"
            ]
        );
        assert_eq!(all("name"), ["", "", "Anna", "", ""]);
        assert_eq!(all("office1"), ["115", "089555123", "", "**201", ""]);
        assert_eq!(all("mobile1"), ["", "", "0172", "", "01711234567"]);
        assert_eq!(all("home1"), ["", "0043123456", "", "", ""]);
        for key in ["office2", "mobile2", "home2"] {
            assert!(all(key).iter().all(|v| v.is_empty()));
        }
    }

    #[test]
    fn central_book_stays_within_the_limits_of_the_base() {
        let many: Vec<Row> = (0..CENTRAL_MAX_ENTRIES + 3)
            .map(|i| row(&format!("Person {i:04}"), &[("hm", "0891234567")]))
            .collect();
        let (body, dropped) = central_book(&many);
        assert_eq!(dropped, 3);
        assert_eq!(body.matches("<entry ").count(), CENTRAL_MAX_ENTRIES);
        // The first rows stay.
        assert!(body.contains("Person 0000") && !body.contains("Person 2000"));
        let long: Vec<Row> = (0..100)
            .map(|_| row(&"x".repeat(50_000), &[("hm", "0891234567")]))
            .collect();
        let (body, dropped) = central_book(&long);
        assert!(dropped > 0 && body.len() <= CENTRAL_MAX_BYTES);
    }

    #[test]
    fn rejects_other_commands_and_types() {
        let ask = |q: &str| respond(&parse_query(q), &rows(), &normalize);
        assert!(ask("").contains("<errorid>2</errorid>"));
        assert!(ask("command=get_list&type=yp").contains("<errorid>6</errorid>"));
        assert!(ask("command=get_list&type=pb&first=1&last=2").contains("<errorid>4</errorid>"));
        // TalkOps has no cities.
        let body = ask("command=get_list&type=pb&ln=*&ct=Bochum&first=1");
        assert_eq!(attributes(&body)[0], "0");
    }
}
