//! The two languages sheet-dash speaks, and what Arabic needs around numbers.

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    #[default]
    En,
    Ar,
}

impl Lang {
    /// The text in this language.
    pub fn pick<T>(self, en: T, ar: T) -> T {
        match self {
            Lang::En => en,
            Lang::Ar => ar,
        }
    }
}

/// What the user chose in Settings. `Auto` follows the file, then Windows.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum LangChoice {
    #[default]
    Auto,
    En,
    Ar,
}

/// The choice together with the language Windows is in.
#[derive(Clone, Copy, Default, Debug)]
pub struct Speak {
    pub choice: LangChoice,
    pub system: Lang,
}

impl Speak {
    /// The language for a file with these headers: Arabic when most of them are.
    pub fn resolve(self, headers: &[String]) -> Lang {
        match self.choice {
            LangChoice::En => Lang::En,
            LangChoice::Ar => Lang::Ar,
            LangChoice::Auto if mostly_arabic(headers) => Lang::Ar,
            LangChoice::Auto => self.system,
        }
    }
}

pub fn mostly_arabic(headers: &[String]) -> bool {
    headers.iter().filter(|h| h.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c))).count() * 2 > headers.len()
}

/// Keeps a number or a code reading left to right inside an Arabic sentence.
pub fn ltr(s: impl std::fmt::Display) -> String {
    format!("\u{2066}{s}\u{2069}")
}

/// How Arabic counts a word: one, two, three to ten, eleven to ninety-nine, and the rest.
pub struct Noun {
    pub one: &'static str,
    pub two: &'static str,
    pub few: &'static str,
    pub many: &'static str,
    pub other: &'static str,
}

pub const ROW: Noun = Noun { one: "صف واحد", two: "صفّان", few: "صفوف", many: "صفًا", other: "صف" };
pub const CELL: Noun = Noun { one: "خلية واحدة", two: "خليتان", few: "خلايا", many: "خلية", other: "خلية" };

pub fn count_ar(n: usize, noun: &Noun) -> String {
    let word = match (n, n % 100) {
        (1, _) => return noun.one.to_string(),
        (2, _) => return noun.two.to_string(),
        (_, 3..=10) => noun.few,
        (_, 11..=99) => noun.many,
        _ => noun.other,
    };
    format!("{} {word}", ltr(crate::fmt::number(n as f64)))
}

/// Why a column is added up or averaged, in the chosen language. The English is the key.
pub fn why(lang: Lang, en: &'static str) -> &'static str {
    if lang == Lang::En {
        return en;
    }
    match en {
        "the header says it is already an average" => "العنوان يقول إنه متوسط بالفعل",
        "it counts things" => "العمود يَعُدّ أشياء",
        "it is an amount for one unit" => "القيمة للوحدة الواحدة",
        "it is each row's total price" => "القيمة هي السعر الإجمالي لكل صف",
        "prices, rates and balances don't add up" => "الأسعار والمعدلات والأرصدة لا تُجمع",
        "scores, ages and ratings don't add up" => "الدرجات والأعمار والتقييمات لا تُجمع",
        "it is an amount of money" => "القيمة مبلغ من المال",
        "the header says it is a total" => "العنوان يقول إنه إجمالي",
        "the header sounds like an amount of money" => "العنوان يبدو كمبلغ مالي",
        "its values are money, though the header doesn't say what kind" => "القيم مبالغ مالية، لكن العنوان لا يوضح نوعها",
        "its header doesn't say what it measures" => "العنوان لا يوضح ما يقيسه",
        "percentages don't add up" => "النسب المئوية لا تُجمع",
        "you chose this" => "أنت اخترت ذلك",
        "it looks like how much there was at one moment, and the sheet covers several dates" => "القيمة تبدو رصيدًا في لحظة معينة، والملف يغطي عدة تواريخ",
        "balances usually don't add up, though one row per customer or account would" => "الأرصدة لا تُجمع عادةً، إلا إذا كان كل صف لعميل أو حساب مختلف",
        "it is a price, though with no quantity column it may be what each row paid" => "القيمة سعر، لكن لعدم وجود عمود للكمية قد تكون ما دُفع في كل صف",
        "the header says it is a total, but nothing in the sheet says of what" => "العنوان يقول إنه إجمالي، لكن الملف لا يوضح إجمالي ماذا",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arabic_counts_change_with_the_number() {
        let plain = |n| count_ar(n, &ROW).replace(['\u{2066}', '\u{2069}'], "");
        assert_eq!(plain(1), "صف واحد");
        assert_eq!(plain(2), "صفّان");
        assert_eq!(plain(7), "7 صفوف");
        assert_eq!(plain(40), "40 صفًا");
        assert_eq!(plain(100), "100 صف");
        assert_eq!(plain(105), "105 صفوف");
    }

    #[test]
    fn automatic_follows_the_file_then_windows() {
        let arabic = ["المبلغ".to_string(), "التاريخ".to_string()];
        let english = ["Amount".to_string()];
        let auto = Speak::default();
        assert_eq!(auto.resolve(&arabic), Lang::Ar);
        assert_eq!(auto.resolve(&english), Lang::En);
        assert_eq!(Speak { system: Lang::Ar, ..auto }.resolve(&english), Lang::Ar);
        assert_eq!(Speak { choice: LangChoice::En, ..auto }.resolve(&arabic), Lang::En);
    }
}
