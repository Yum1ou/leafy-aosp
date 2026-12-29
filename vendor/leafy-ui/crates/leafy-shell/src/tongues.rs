//! What stands on the letter keys in each language, and which letters a
//! long press shows first.

pub struct Tongue {
    /// Languages that write like this.
    pub codes: &'static [&'static str],
    pub rows: [&'static str; 3],
    /// Has capitals; without them there is no shift.
    pub cased: bool,
    pub latin: bool,
    /// Letters under others: "е ё" gives ё on е.
    pub under: &'static [&'static str],
}

const fn latin(codes: &'static [&'static str], rows: [&'static str; 3]) -> Tongue {
    Tongue { codes, rows, cased: true, latin: true, under: &[] }
}

const fn cased(codes: &'static [&'static str], rows: [&'static str; 3], under: &'static [&'static str]) -> Tongue {
    Tongue { codes, rows, cased: true, latin: false, under }
}

const fn plain(codes: &'static [&'static str], rows: [&'static str; 3], under: &'static [&'static str]) -> Tongue {
    Tongue { codes, rows, cased: false, latin: false, under }
}

/// The first is for every language that is not named.
pub static ALL: &[Tongue] = &[
    latin(&["en"], ["q w e r t y u i o p", "a s d f g h j k l", "z x c v b n m"]),
    latin(&["de"], ["q w e r t z u i o p ü", "a s d f g h j k l ö ä", "y x c v b n m"]),
    latin(&["cs", "sk", "hu", "sl", "hr", "bs", "sq"], ["q w e r t z u i o p", "a s d f g h j k l", "y x c v b n m"]),
    latin(&["fr", "br"], ["a z e r t y u i o p", "q s d f g h j k l m", "w x c v b n '"]),
    latin(&["es", "gl", "eu", "fil", "tl"], ["q w e r t y u i o p", "a s d f g h j k l ñ", "z x c v b n m"]),
    latin(&["ca"], ["q w e r t y u i o p", "a s d f g h j k l ç", "z x c v b n m"]),
    latin(&["sv", "fi"], ["q w e r t y u i o p å", "a s d f g h j k l ö ä", "z x c v b n m"]),
    latin(&["nb", "no", "nn"], ["q w e r t y u i o p å", "a s d f g h j k l ø æ", "z x c v b n m"]),
    latin(&["da"], ["q w e r t y u i o p å", "a s d f g h j k l æ ø", "z x c v b n m"]),
    latin(&["et"], ["q w e r t y u i o p ü", "a s d f g h j k l ö ä", "z x c v b n m õ"]),
    latin(&["is"], ["q w e r t y u i o p ð", "a s d f g h j k l æ ö", "z x c v b n m þ"]),
    latin(&["tr", "az"], ["q w e r t y u ı o p ğ ü", "a s d f g h j k l ş i", "z x c v b n m ö ç"]),
    cased(&["ru"], ["й ц у к е н г ш щ з х", "ф ы в а п р о л д ж э", "я ч с м и т ь б ю"], &["е ё", "ь ъ"]),
    cased(&["be"], ["й ц у к е н г ш ў з х", "ф ы в а п р о л д ж э", "я ч с м і т ь б ю"], &["е ё"]),
    cased(&["uk"], ["й ц у к е н г ш щ з х ї", "ф і в а п р о л д ж є", "я ч с м и т ь б ю"], &["г ґ", "ь '"]),
    cased(&["bg"], ["я в е р т ъ у и о п ч", "а с д ф г х й к л ш щ", "з ь ц ж б н м ю"], &["и ѝ"]),
    cased(&["mk"], ["љ њ е р т ѕ у и о п ш", "а с д ф г х ј к л ч ќ", "з џ ц в б н м ѓ ж"], &["е ѐ", "и ѝ"]),
    cased(&["sr"], ["љ њ е р т з у и о п ш", "а с д ф г х ј к л ч ћ", "ѕ џ ц в б н м ђ ж"], &[]),
    cased(&["kk", "ky", "mn", "tt"], ["й ц у к е н г ш щ з х", "ф ы в а п р о л д ж э", "я ч с м и т ь б ю"], &["а ә", "и і", "н ң", "г ғ", "у ү ұ", "к қ", "о ө", "х һ", "е ё", "ь ъ"]),
    cased(&["el"], ["ς ε ρ τ υ θ ι ο π", "α σ δ φ γ η ξ κ λ", "ζ χ ψ ω β ν μ"], &["ε έ", "υ ύ ϋ ΰ", "ι ί ϊ ΐ", "ο ό", "α ά", "η ή", "ω ώ"]),
    cased(&["hy"], ["ք ո ե ռ տ ը ւ ի օ պ", "ա ս դ ֆ գ հ ճ կ լ", "զ ղ ց վ բ ն մ"], &["ո օ", "ե է և", "ռ ր", "տ թ", "պ փ", "ս շ", "դ ձ", "ճ ջ չ", "կ խ", "զ ժ", "ց ծ", "հ յ"]),
    plain(&["ka"], ["ქ წ ე რ ტ ყ უ ი ო პ", "ა ს დ ფ გ ჰ ჯ კ ლ", "ზ ხ ც ვ ბ ნ მ"], &["წ ჭ", "რ ღ", "ტ თ", "ს შ", "ჯ ჟ", "ზ ძ", "ც ჩ"]),
    plain(&["he", "iw", "yi"], ["ק ר א ט ו ן ם פ", "ש ד ג כ ע י ח ל ך ף", "ז ס ב ה נ מ צ ת ץ"], &["ג ג׳", "ז ז׳", "צ צ׳", "ץ ץ׳"]),
    plain(&["ar"], ["ض ص ث ق ف غ ع ه خ ح ج", "ش س ي ب ل ا ت ن م ك ط", "ذ ء ؤ ر ى ة و ز ظ د"], &["ا أ إ آ ٱ", "ي ئ ى", "و ؤ", "ه ة", "ل لا", "ك گ", "ب پ", "ف ڤ", "ج چ"]),
    plain(&["fa"], ["ض ص ث ق ف غ ع ه خ ح ج", "ش س ی ب ل ا ت ن م ک گ", "ظ ط ز ر ذ د پ و چ"], &["ا آ أ إ", "ی ئ ي", "و ؤ", "ز ژ", "ه ة ۀ"]),
    plain(&["ur"], ["ط ص ھ د ٹ پ ت ب ج ح", "م و ر ن ل ہ ا ک ی", "ق ف ے س ش غ ع"], &["ط ظ", "ص ض", "د ڈ ذ", "ت ث ة", "ج چ", "ح خ", "و ؤ", "ر ڑ ز ژ", "ن ں", "ہ ۂ ۃ", "ا آ أ", "ک گ", "ی ئ"]),
];

pub fn of(code: &str) -> &'static Tongue {
    ALL.iter().find(|t| t.codes.contains(&code)).unwrap_or(&ALL[0])
}

/// Letters of a language that uses the Latin ones: first under a long press.
pub fn own(code: &str) -> &'static str {
    match code {
        "pl" => "ąćęłńóśźż",
        "cs" => "áčďéěíňóřšťúůýž",
        "sk" => "áäčďéíĺľňóôŕšťúýž",
        "de" => "äöüß",
        "hu" => "áéíóöőúüű",
        "sl" => "čšž",
        "hr" | "bs" => "čćđšž",
        "sq" => "çë",
        "fr" | "br" => "àâæçéèêëîïôœùûüÿñ",
        "es" | "gl" | "eu" => "áéíñóúü",
        "ca" => "àçéèíïóòúü",
        "pt" => "ãáàâçéêíõóôú",
        "it" => "àèéìòù",
        "ro" => "ăâîșț",
        "nl" => "éëïóöü",
        "sv" | "fi" => "åäö",
        "nb" | "no" | "nn" | "da" => "åæø",
        "et" => "äöõüšž",
        "is" => "áðéíóúýþæö",
        "lt" => "ąčęėįšųūž",
        "lv" => "āčēģīķļņšūž",
        "tr" | "az" => "çğıöşüə",
        "vi" => "ăâđêôơưáàảãạắằẳẵặấầẩẫậéèẻẽẹếềểễệíìỉĩịóòỏõọốồổỗộớờởỡợúùủũụứừửữựýỳỷỹỵ",
        "cy" => "âêîôûŵŷ",
        "ga" | "gd" => "áéíóúàèìòù",
        "mt" => "ċġħż",
        "eo" => "ĉĝĥĵŝŭ",
        _ => "",
    }
}

/// The letter without its marks, for finding it under a key.
pub fn base(c: char) -> char {
    match c {
        'à'..='æ' | 'ā' | 'ă' | 'ą' | 'ạ'..='ặ' => 'a',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'ð' | 'ď' | 'đ' => 'd',
        'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' | 'ẹ'..='ệ' | 'ə' => 'e',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'ĥ' | 'ħ' => 'h',
        'ì'..='ï' | 'ĩ' | 'ī' | 'į' | 'ı' | 'ỉ' | 'ị' => 'i',
        'ĵ' => 'j',
        'ķ' => 'k',
        'ĺ' | 'ļ' | 'ľ' | 'ł' => 'l',
        'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
        'ò'..='ö' | 'ø' | 'ō' | 'ő' | 'œ' | 'ơ' | 'ọ'..='ợ' => 'o',
        'ŕ' | 'ř' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' | 'ß' => 's',
        'ţ' | 'ť' | 'ț' | 'þ' => 't',
        'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' | 'ư' | 'ụ'..='ự' => 'u',
        'ŵ' => 'w',
        'ý' | 'ÿ' | 'ŷ' | 'ỳ' | 'ỵ' | 'ỷ' | 'ỹ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        // Cyrillic and Greek ones that are typed without them.
        'ё' => 'е',
        'ѝ' => 'и',
        'ά' => 'α',
        'έ' => 'ε',
        'ή' => 'η',
        'ί' | 'ϊ' | 'ΐ' => 'ι',
        'ό' => 'ο',
        'ύ' | 'ϋ' | 'ΰ' => 'υ',
        'ώ' => 'ω',
        'ς' => 'σ',
        'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
        'ى' | 'ی' => 'ي',
        'ک' => 'ك',
        '’' => '\'',
        c => c,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_language_has_keys_of_one_letter_that_fit() {
        for t in ALL {
            for r in t.rows {
                assert!(r.split(' ').all(|k| k.chars().count() == 1), "{:?}: {r}", t.codes);
                assert!(r.split(' ').count() <= 12, "{:?}", t.codes);
            }
            let keys: Vec<&str> = t.rows.iter().flat_map(|r| r.split(' ')).collect();
            let mut once = keys.clone();
            once.sort();
            once.dedup();
            assert_eq!(once.len(), keys.len(), "{:?} has a letter twice", t.codes);
            assert!(t.under.iter().all(|u| keys.contains(&u.split(' ').next().unwrap())), "{:?}", t.codes);
        }
        assert_eq!(of("pl").codes, ["en"]);
        assert_eq!(of("uk").rows[1].split(' ').nth(1), Some("і"));
        assert!(own("cs").chars().all(|c| base(c).is_ascii()));
        assert!(own("vi").chars().all(|c| base(c).is_ascii()));
    }
}
