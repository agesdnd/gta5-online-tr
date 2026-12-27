use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::{BTreeMap, HashSet};

/// Normalizes text to lowercase alphanumeric (with Turkish chars) for comparison/cache keys.
pub fn normalize_key(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last_space = true;
    for ch in text.to_lowercase().chars() {
        if ch.is_alphanumeric() {
            out.push(ch);
            last_space = false;
        } else if !last_space {
            out.push(' ');
            last_space = true;
        }
    }
    out.trim().to_string()
}

/// Character-level normalized Levenshtein similarity in 0.0..=1.0.
/// Handles OCR jitter like "Go to Davis." vs "Go to Dav1s" (~0.91).
pub fn text_similarity(a: &str, b: &str) -> f64 {
    let na = normalize_key(a);
    let nb = normalize_key(b);
    if na.is_empty() || nb.is_empty() {
        return 0.0;
    }
    if na == nb {
        return 1.0;
    }
    let ca: Vec<char> = na.chars().take(240).collect();
    let cb: Vec<char> = nb.chars().take(240).collect();
    let n = ca.len();
    let m = cb.len();
    let max_len = n.max(m);
    let mut prev: Vec<usize> = (0..=m).collect();
    let mut curr = vec![0usize; m + 1];
    for i in 1..=n {
        curr[0] = i;
        for j in 1..=m {
            let cost = usize::from(ca[i - 1] != cb[j - 1]);
            curr[j] = (prev[j] + 1).min(curr[j - 1] + 1).min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    1.0 - (prev[m] as f64 / max_len as f64)
}

static COMMON_WORDS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    [
        "the",
        "to",
        "of",
        "and",
        "in",
        "is",
        "it",
        "you",
        "that",
        "he",
        "was",
        "for",
        "on",
        "are",
        "with",
        "as",
        "his",
        "they",
        "be",
        "at",
        "one",
        "have",
        "this",
        "from",
        "or",
        "had",
        "by",
        "not",
        "but",
        "what",
        "some",
        "we",
        "can",
        "out",
        "other",
        "were",
        "all",
        "there",
        "when",
        "up",
        "use",
        "your",
        "how",
        "said",
        "an",
        "each",
        "she",
        "which",
        "do",
        "their",
        "time",
        "if",
        "will",
        "way",
        "about",
        "many",
        "then",
        "them",
        "would",
        "like",
        "so",
        "these",
        "her",
        "long",
        "make",
        "thing",
        "see",
        "him",
        "two",
        "has",
        "look",
        "more",
        "day",
        "could",
        "go",
        "come",
        "did",
        "my",
        "no",
        "get",
        "take",
        "into",
        "back",
        "just",
        "now",
        "know",
        "here",
        "need",
        "want",
        "been",
        "who",
        "where",
        "why",
        "over",
        "only",
        "also",
        "after",
        "before",
        "still",
        "even",
        "very",
        "much",
        "any",
        "our",
        "us",
        "me",
        "press",
        "hold",
        "open",
        "close",
        "enter",
        "exit",
        "drive",
        "deliver",
        "collect",
        "steal",
        "kill",
        "destroy",
        "lose",
        "cops",
        "police",
        "mission",
        "heist",
        "vehicle",
        "car",
        "boat",
        "plane",
        "heli",
        "chopper",
        "submarine",
        "kosatka",
        "lester",
        "pavel",
        "franklin",
        "lamar",
        "trevor",
        "michael",
        "davis",
        "los",
        "santos",
        "blaine",
        "county",
        "bunker",
        "nightclub",
        "arcade",
        "agency",
        "cargo",
        "supplies",
        "supply",
        "resupply",
        "money",
        "cash",
        "safe",
        "phone",
        "call",
        "message",
        "player",
        "players",
        "team",
        "crew",
        "target",
        "targets",
        "area",
        "location",
        "waypoint",
        "map",
        "menu",
        "session",
        "invite",
        "ceo",
        "vip",
        "president",
        "club",
        "wanted",
        "level",
        "wait",
        "waiting",
        "follow",
        "meet",
        "return",
        "head",
        "leave",
        "escape",
        "protect",
        "hack",
        "search",
        "find",
        "buy",
        "sell",
        "ready",
        "start",
        "started",
        "stop",
        "help",
        "please",
        "thanks",
        "thank",
        "bro",
        "man",
        "guy",
        "guys",
        "hey",
        "yeah",
        "yes",
        "ok",
        "okay",
        "sure",
        "sorry",
        "don",
        "cant",
        "wont",
        "let",
        "got",
        "gonna",
        "wanna",
        "gotta",
        "right",
        "left",
        "good",
        "bad",
        "big",
        "new",
        "next",
        "last",
        "down",
        "off",
        "away",
        "again",
        "keep",
        "stay",
        "move",
        "run",
        "shoot",
        "drop",
        "pick",
        "grab",
        "check",
        "watch",
        "listen",
        "talk",
        "tell",
        "give",
        "bring",
        "send",
        "pay",
        "cut",
        "share",
        "setup",
        "prep",
        "job",
        "boss",
        "friend",
        "enemy",
        "enemies",
        "guard",
        "guards",
        "security",
        "camera",
        "cameras",
        "vault",
        "key",
        "code",
        "door",
        "gate",
        "truck",
        "van",
        "bike",
        "gun",
        "weapon",
        "ammo",
        "armor",
        "health",
        "dead",
        "died",
        "killed",
        "wasted",
        "busted",
        "failed",
        "passed",
        "complete",
        "completed",
        "available",
        "unlocked",
        "earned",
        "received",
        "joined",
        "organization",
        "associate",
        "bodyguard",
        "rival",
        "warehouse",
        "garage",
        "hangar",
        "facility",
        "office",
        "apartment",
        "penthouse",
        "casino",
        "yacht",
        "lab",
        "shop",
        "store",
        "bank",
        "airport",
        "dock",
        "beach",
        "hill",
        "street",
        "road",
        "highway",
        "bridge",
        "tunnel",
        "roof",
        "building",
        "floor",
        "room",
        "inside",
        "outside",
        "near",
        "far",
        "fast",
        "slow",
        "quick",
        "hurry",
        "careful",
        "dont",
        "im",
        "ive",
        "ill",
        "youre",
        "theyre",
        "weve",
        "hes",
        "shes",
        "its",
        "thats",
        "theres",
        "cannot",
        "must",
        "should",
        "needs",
        "took",
        "taken",
        "going",
        "coming",
        "getting",
        "making",
        "looking",
        "trying",
        "working",
        "driving",
        "flying",
        "running",
        "killing",
        "stealing",
        "delivering",
        "protecting",
        "hacking",
        "searching",
        "finding",
        "buying",
        "selling",
        "securoserv",
        "merryweather",
        "pegasus",
        "mors",
        "mutual",
        "ammu",
        "nation",
        "oppressor",
        "sparrow",
        "kuruma",
        "deluxo",
        "toreador",
        "avenger",
        "terrorbyte",
        "acid",
        "salvage",
        "yard",
        "bail",
        "garment",
        "factory",
        "passive",
        "mode",
        "interaction",
        "freemode",
        "signal",
        "jammer",
        "package",
        "packages",
        "crate",
        "crates",
        "goods",
        "product",
        "stock",
        "equipment",
        "intel",
        "scope",
        "approach",
        "compound",
        "island",
        "cayo",
        "perico",
        "diamond",
        "maze",
        "paleto",
        "sandy",
        "shores",
        "vinewood",
        "vespucci",
        "del",
        "perro",
        "chumash",
        "burro",
        "mesa",
        "cypress",
        "flats",
        "terminal",
        "elysian",
        "mirror",
        "park",
        "rockford",
        "hills",
        "burton",
        "hawick",
        "alta",
        "pillbox",
        "textile",
        "city",
        "strawberry",
        "chamberlain",
        "rancho",
        "banning",
        "pacific",
        "bluffs",
        "tongva",
        "zancudo",
        "grapeseed",
        "alamo",
        "senora",
        "harmony",
        "route",
        "chilliad",
        "source",
        "heat",
        "supplies",
        "board",
        "planning",
        "escape",
    ]
    .into_iter()
    .collect()
});

static ACRONYMS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    [
        "CEO", "VIP", "MC", "LS", "RP", "JP", "LSPD", "FIB", "IAA", "NPC", "MK", "HQ", "GPS",
        "ATM", "DJ", "GTA", "OK", "TV", "PM", "AM", "HP", "XP", "GG", "AFK", "BRB", "LSC", "MOC",
    ]
    .into_iter()
    .collect()
});

static RE_JUNK: Lazy<Regex> = Lazy::new(|| Regex::new(r"[|~^_\\°•▪■©®™=<>{}\[\]]").unwrap());
static RE_MULTI_SPACE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\s+").unwrap());
static RE_CONSONANT_RUN: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)[bcdfghjklmnpqrstvwxz]{5,}").unwrap());
static RE_VOWEL: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)[aeiouy]").unwrap());
static RE_EDGE_NOISE_LEAD: Lazy<Regex> = Lazy::new(|| Regex::new(r#"^[^A-Za-z0-9"'(]+"#).unwrap());
static RE_SINGLE_LEAD: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^([B-HJ-Zb-hj-z0-9])\s+([A-Za-z]{2,})").unwrap());
static RE_SINGLE_TAIL: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"([.!?])\s+[A-Za-z0-9]\s*$").unwrap());
static RE_APOST_T: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)\b(don|can|won|isn|aren|wasn|weren|didn|doesn|haven|hasn|shouldn|wouldn|couldn)\s*'\s*t\b").unwrap()
});
static RE_APOST_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)\b(you|they|we)\s*'\s*re\b").unwrap());
static RE_APOST_S: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)\b(it|that|there|he|she|what|who)\s*'\s*s\b").unwrap());
static RE_SPEAKER: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^[A-Za-z][A-Za-z0-9 .'-]{1,22}:\s+\S").unwrap());
static RE_OBJECTIVE_EN: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^(Go to|Drive to|Head to|Return to|Deliver|Lose the|Wait for|Enter|Leave|Exit|Kill|Take out|Eliminate|Collect|Steal|Follow|Meet|Escape|Protect|Destroy|Hack|Search|Find|Reach|Fly to|Sail to|Pick up|Drop off|Get in|Get out|Get on|Board|Park|Parachute|Scope out|Infiltrate|Clear|Defend|Survive|Locate|Recover|Retrieve|Secure|Escort)\b").unwrap()
});
static RE_OBJECTIVE_TR: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)\b(git|gidin|teslim et|teslim edin|kurtul|kurtulun|bekle|bekleyin|gir|girin|çık|çıkın|öldür|öldürün|etkisiz hale getir|topla|toplayın|çal|çalın|takip et|buluş|kaç|kaçın|koru|yok et|ele geçir)\.?$").unwrap()
});
static RE_PAUSE_MENU: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)\b(MAP\s+BRIEF|ONLINE\s+FRIENDS|FRIENDS\s+GALLERY|ROCKSTAR\s+EDITOR|SETTINGS\s+STORE|LOADING\s+STORY|JOINING\s+GTA\s+ONLINE|SAVING\s+FAILED|RETURN\s+TO\s+GRAND\s+THEFT)\b").unwrap()
});
static RE_CHAT_PREFIX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"^((?:\[(?:ALL|TEAM|ORG|MC|CREW|CEO)\]\s*)?)([A-Za-z0-9_.\-\[\]]{2,24}):(\s+.*)$")
        .unwrap()
});
static RE_FEED_TWO_PLAYERS: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^([A-Za-z0-9_.\-]{2,24})\s+(killed|obliterated|eliminated|mugged)\s+([A-Za-z0-9_.\-]{1,23}[A-Za-z0-9_\-])([.!?]?)$").unwrap()
});
static RE_FEED_ONE_PLAYER: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^([A-Za-z0-9_.\-]{2,24})\s+((?:left|joined|died|committed suicide|activated|registered|became|went off the radar|started|delivered|destroyed|collected|stole|is selling|is moving|has set a bounty)\b.*)$").unwrap()
});

/// Detects Turkish-specific characters (echo guard: never re-translate our own overlay!).
pub fn looks_like_turkish_echo(text: &str) -> bool {
    text.chars().any(|c| {
        matches!(
            c,
            'ğ' | 'Ğ' | 'ş' | 'Ş' | 'ı' | 'İ' | 'ö' | 'Ö' | 'ü' | 'Ü' | 'ç' | 'Ç'
        )
    })
}

/// Detects GTA Pause/Loading/Map screen text so overlays stay quiet during menus.
pub fn is_pause_or_loading_text(text: &str) -> bool {
    let t = text.trim();
    if t.eq_ignore_ascii_case("LOADING") || t.eq_ignore_ascii_case("SAVING") {
        return true;
    }
    RE_PAUSE_MENU.is_match(t)
}

fn has_triple_repeat(s: &str) -> bool {
    let mut prev = '\0';
    let mut count = 0u32;
    for ch in s.to_lowercase().chars() {
        if ch == prev {
            count += 1;
            if count >= 3 {
                return true;
            }
        } else {
            prev = ch;
            count = 1;
        }
    }
    false
}

fn is_clean_word_token(token: &str) -> bool {
    let letters: String = token.chars().filter(|c| c.is_ascii_alphabetic()).collect();
    if letters.is_empty() {
        return false;
    }
    if letters.len() == 1 {
        return letters == "I" || letters.eq_ignore_ascii_case("a");
    }
    if ACRONYMS.contains(letters.to_uppercase().as_str()) {
        return true;
    }
    if has_triple_repeat(&letters) {
        return false;
    }
    if RE_CONSONANT_RUN.is_match(&letters) {
        return false;
    }
    RE_VOWEL.is_match(&letters)
}

fn clean_single_line(line: &str) -> String {
    let s = RE_JUNK.replace_all(line, " ");
    let s = RE_MULTI_SPACE.replace_all(s.trim(), " ").to_string();
    let s = s
        .replace("l'm", "I'm")
        .replace("l'll", "I'll")
        .replace("l've", "I've")
        .replace("l'd", "I'd");
    let s = RE_APOST_T.replace_all(&s, "$1't").to_string();
    let s = RE_APOST_RE.replace_all(&s, "$1're").to_string();
    let s = RE_APOST_S.replace_all(&s, "$1's").to_string();
    let s = RE_EDGE_NOISE_LEAD.replace(&s, "").to_string();
    let s = RE_SINGLE_LEAD.replace(&s, "$2").to_string();
    let s = RE_SINGLE_TAIL.replace(&s, "$1").to_string();
    RE_MULTI_SPACE.replace_all(s.trim(), " ").to_string()
}

fn validate_line(line: &str, zone_key: &str) -> bool {
    if line.len() < 4 || looks_like_turkish_echo(line) || is_pause_or_loading_text(line) {
        return false;
    }
    let letters = line.chars().filter(|c| c.is_ascii_alphabetic()).count();
    let min_letters = if zone_key == "Subtitle" { 5 } else { 8 };
    if letters < min_letters {
        return false;
    }
    if (letters as f64 / line.len() as f64) < 0.56 {
        return false;
    }

    let mut alpha_tokens = 0usize;
    let mut clean_tokens = 0usize;
    let mut known_words = 0usize;
    let mut multi_char_clean = 0usize;

    for raw_tok in line.split_whitespace() {
        let core = raw_tok.trim_matches(|c: char| !c.is_ascii_alphanumeric());
        if core.is_empty() {
            continue;
        }
        let alpha: String = core.chars().filter(|c| c.is_ascii_alphabetic()).collect();
        if alpha.is_empty() {
            continue;
        }
        alpha_tokens += 1;
        if is_clean_word_token(core) {
            clean_tokens += 1;
            if alpha.len() >= 2 {
                multi_char_clean += 1;
            }
        }
        let lower_core = core.to_lowercase();
        let lower_base = lower_core.replace('\'', "");
        let lower_alpha = alpha.to_lowercase();
        if COMMON_WORDS.contains(lower_core.as_str())
            || COMMON_WORDS.contains(lower_base.as_str())
            || COMMON_WORDS.contains(lower_alpha.as_str())
        {
            known_words += 1;
        }
    }

    if alpha_tokens == 0 {
        return false;
    }
    let clean_ratio = clean_tokens as f64 / alpha_tokens as f64;
    if clean_ratio < 0.60 {
        return false;
    }
    if zone_key == "Subtitle" {
        known_words >= 1 || (multi_char_clean >= 2 && letters >= 8 && clean_ratio >= 0.80)
    } else {
        if multi_char_clean < 2 {
            return false;
        }
        (known_words >= 1 && clean_ratio >= 0.65)
            || (multi_char_clean >= 3 && letters >= 14 && clean_ratio >= 0.85)
    }
}

/// Cleans OCR artifacts and validates whether text is real English game text.
pub fn sanitize_and_validate_ocr(raw: &str, zone_key: &str, keep_lines: bool) -> Option<String> {
    sanitize_and_validate_ocr_lang(raw, zone_key, keep_lines, true)
}

fn validate_non_english_line(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.is_empty() || is_pause_or_loading_text(trimmed) {
        return false;
    }
    let total_chars = trimmed.chars().filter(|c| !c.is_whitespace()).count();
    if total_chars == 0 {
        return false;
    }
    let letters = trimmed.chars().filter(|c| c.is_alphabetic()).count();
    let has_cjk_or_kana = trimmed.chars().any(|c| {
        let u = c as u32;
        (0x3040..=0x30FF).contains(&u)
            || (0x4E00..=0x9FFF).contains(&u)
            || (0xAC00..=0xD7AF).contains(&u)
    });
    if has_cjk_or_kana {
        letters >= 2 && (letters as f64 / total_chars as f64) >= 0.45
    } else {
        letters >= 5 && (letters as f64 / total_chars as f64) >= 0.50
    }
}

/// Language-aware OCR sanitizer: uses strict English game validation for `en*` OCR,
/// and Unicode script validation for `ja`, `ko`, `zh`, `ru`, `de`, `es`, `fr`, etc.
pub fn sanitize_and_validate_ocr_lang(
    raw: &str,
    zone_key: &str,
    keep_lines: bool,
    is_english: bool,
) -> Option<String> {
    if raw.trim().is_empty() {
        return None;
    }
    if !is_english {
        if keep_lines {
            let good: Vec<String> = raw
                .lines()
                .map(|l| RE_MULTI_SPACE.replace_all(l.trim(), " ").to_string())
                .filter(|l| validate_non_english_line(l))
                .collect();
            return if good.is_empty() {
                None
            } else {
                Some(good.join("\n"))
            };
        }
        let flat = RE_MULTI_SPACE.replace_all(raw.trim(), " ").to_string();
        return if validate_non_english_line(&flat) {
            Some(flat)
        } else {
            None
        };
    }

    if keep_lines {
        let good: Vec<String> = raw
            .lines()
            .map(clean_single_line)
            .filter(|l| validate_line(l, zone_key))
            .collect();
        if good.is_empty() {
            None
        } else {
            Some(good.join("\n"))
        }
    } else {
        let flat = clean_single_line(&RE_MULTI_SPACE.replace_all(raw, " "));
        if validate_line(&flat, zone_key) {
            Some(flat)
        } else {
            None
        }
    }
}

/// Computes Character Error Rate (Levenshtein edit distance / expected char length) for OCR benchmarking.
pub fn char_error_rate(expected: &str, actual: &str) -> f32 {
    let e: Vec<char> = expected.trim().chars().collect();
    let a: Vec<char> = actual.trim().chars().collect();
    if e.is_empty() && a.is_empty() {
        return 0.0;
    }
    if e.is_empty() {
        return 1.0;
    }
    let mut prev: Vec<usize> = (0..=a.len()).collect();
    let mut curr = vec![0usize; a.len() + 1];
    for (i, &ec) in e.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &ac) in a.iter().enumerate() {
            let cost = usize::from(ec != ac);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[a.len()] as f32 / e.len() as f32
}

/// Scores OCR output quality in `0.0..=1.0` for lightweight Dual-Pass OCR Consensus.
pub fn score_ocr_quality(text: &str, is_english: bool) -> f64 {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return 0.0;
    }
    if !is_english {
        let non_ws = trimmed
            .chars()
            .filter(|c| !c.is_whitespace())
            .count()
            .max(1);
        let alpha = trimmed.chars().filter(|c| c.is_alphabetic()).count();
        return (alpha as f64 / non_ws as f64).clamp(0.0, 1.0);
    }
    let mut total = 0usize;
    let mut clean = 0usize;
    let mut known = 0usize;
    for raw_tok in trimmed.split_whitespace() {
        let core = raw_tok.trim_matches(|c: char| !c.is_ascii_alphanumeric());
        if core.is_empty() {
            continue;
        }
        total += 1;
        if is_clean_word_token(core) {
            clean += 1;
        }
        let lc = core.to_lowercase();
        let lb = lc.replace('\'', "");
        if COMMON_WORDS.contains(lc.as_str()) || COMMON_WORDS.contains(lb.as_str()) {
            known += 1;
        }
    }
    if total == 0 {
        return 0.0;
    }
    let clean_r = clean as f64 / total as f64;
    let known_r = known as f64 / total as f64;
    (clean_r * 0.65 + known_r * 0.35).clamp(0.0, 1.0)
}

/// Detects short navigation/mission objectives ("Go to Davis.", "Lose the Cops.").
pub fn is_mission_objective(en_text: &str, tr_text: &str) -> bool {
    let en = en_text.trim();
    let tr = tr_text.trim();
    if en.is_empty() && tr.is_empty() {
        return false;
    }
    if RE_SPEAKER.is_match(en) {
        return false;
    }
    if en.len() <= 85 && RE_OBJECTIVE_EN.is_match(en) {
        return true;
    }
    if tr.len() <= 85 && RE_OBJECTIVE_TR.is_match(tr) {
        return true;
    }
    false
}

/// Curated GTA Online exact/idiom dictionary (125+ entries, 0 ms, natural gaming Turkish).
static CURATED_EXACT: Lazy<Vec<(&'static str, &'static str)>> = Lazy::new(|| {
    vec![
        // Core wanted, combat & mission status
        ("lose the cops", "Polislerden kurtul."),
        ("lose the heat", "Polislerden kurtul."),
        ("evade the police", "Polislerden kaç."),
        ("wasted", "Öldün."),
        ("busted", "Tutuklandın."),
        ("mission passed", "Görev Tamamlandı!"),
        ("mission failed", "Görev Başarısız."),
        ("mission over", "Görev Sona Erdi."),
        ("heist passed", "Soygun Tamamlandı!"),
        ("heist failed", "Soygun Başarısız."),
        ("setup complete", "Kurulum Tamamlandı!"),
        ("prep complete", "Hazırlık Tamamlandı!"),
        ("job complete", "İş Tamamlandı!"),
        ("contract complete", "Sözleşme Tamamlandı!"),
        ("robbery complete", "Soygun Tamamlandı!"),
        ("raid complete", "Baskın Tamamlandı!"),
        ("you died", "Öldün."),
        ("team lives 0", "Takım canı bitti."),
        ("out of bounds", "Görev alanının dışındasın."),
        ("return to the area", "Görev alanına geri dön."),
        // Movement, vehicles & team actions
        ("get in the vehicle", "Araca bin."),
        ("get in the car", "Arabaya bin."),
        ("get in the truck", "Kamyona bin."),
        ("get in the van", "Minibüse bin."),
        ("get in the boat", "Tekneye bin."),
        ("get in the helicopter", "Helikoptere bin."),
        ("get in the plane", "Uçağa bin."),
        ("get on the bike", "Motosiklete bin."),
        ("get out of the vehicle", "Araçtan in."),
        ("exit the vehicle", "Araçtan in."),
        ("leave the vehicle", "Aracı terk et."),
        ("get out of the area", "Bölgeden uzaklaş."),
        ("leave the area", "Bölgeden ayrıl."),
        ("escape the area", "Bölgeden kaç."),
        ("wait for your team", "Ekibini bekle."),
        ("wait for the other players", "Diğer oyuncuları bekle."),
        ("wait for your crew", "Ekibini bekle."),
        ("follow the leader", "Lideri takip et."),
        ("enter the getaway vehicle", "Kaçış aracına bin."),
        ("deliver the getaway vehicle", "Kaçış aracını teslim et."),
        ("park the vehicle", "Aracı park et."),
        // Combat & objectives
        ("take out the targets", "Hedefleri etkisiz hale getir."),
        ("take out the guards", "Muhafızları etkisiz hale getir."),
        ("take out the enemies", "Düşmanları etkisiz hale getir."),
        ("take out the security", "Güvenliği etkisiz hale getir."),
        ("eliminate the targets", "Hedefleri ortadan kaldır."),
        ("eliminate the guards", "Muhafızları etkisiz hale getir."),
        ("clear the area", "Bölgeyi temizle."),
        ("defend the area", "Bölgeyi savun."),
        ("protect the target", "Hedefi koru."),
        ("hack the keypad", "Tuş takımını hackle."),
        ("hack the terminal", "Terminali hackle."),
        ("hack the laptop", "Dizüstü bilgisayarı hackle."),
        ("hack the security panel", "Güvenlik panelini hackle."),
        ("search the area", "Bölgeyi ara."),
        ("collect the package", "Paketi al."),
        ("collect the cash", "Nakit parayı topla."),
        ("collect the loot", "Ganimeti topla."),
        ("collect the supplies", "Malzemeleri al."),
        ("collect the weapons", "Silahları al."),
        ("steal the vehicle", "Aracı çal."),
        ("steal the supplies", "Malzemeleri çal."),
        ("steal the equipment", "Ekipmanı çal."),
        ("destroy the targets", "Hedefleri yok et."),
        ("destroy the supplies", "Malzemeleri imha et."),
        ("destroy the jammers", "Sinyal bozucuları yok et."),
        ("deliver the vehicle", "Aracı teslim et."),
        ("deliver the supplies", "Malzemeleri teslim et."),
        ("deliver the cargo", "Kargoyu teslim et."),
        ("deliver the equipment", "Ekipmanı teslim et."),
        ("deliver the package", "Paketi teslim et."),
        ("deliver the weapons", "Silahları teslim et."),
        // Cayo Perico Heist
        ("scope out the island", "Adada keşif yap."),
        ("scope out the compound", "Yerleşkede keşif yap."),
        ("infiltrate the compound", "Yerleşkeye sız."),
        ("escape the compound", "Yerleşkeden kaç."),
        ("escape the island", "Adadan kaç."),
        ("enter the kosatka", "Kosatka'ya gir."),
        ("return to the kosatka", "Kosatka'ya dön."),
        ("go to the kosatka", "Kosatka'ya git."),
        ("enter the drainage tunnel", "Drenaj tüneline gir."),
        ("cut the grate", "Izgarayı kes."),
        ("steal the primary target", "Ana hedefi çal."),
        ("steal the plasma cutter", "Plazma kesiciyi çal."),
        (
            "steal the fingerprint cloner",
            "Parmak izi kopyalayıcıyı çal.",
        ),
        ("steal the cutting torch", "Kaynak meşalesini çal."),
        ("go to the airstrip", "Uçak pistine git."),
        ("go to the main dock", "Ana iskeleye git."),
        (
            "disable the air defenses",
            "Hava savunmasını devre dışı bırak.",
        ),
        ("el rubio has been alerted", "El Rubio alarma geçti!"),
        // Diamond Casino Heist
        ("enter the casino", "Kumarhaneye gir."),
        ("enter the vault", "Kasaya gir."),
        ("leave the vault", "Kasadan çık."),
        ("exit the casino", "Kumarhaneden çık."),
        ("enter the mantrap", "Güvenlik koridoruna gir."),
        ("go to the buyer", "Alıcıya git."),
        (
            "deliver the loot to the buyer",
            "Ganimeti alıcıya teslim et.",
        ),
        ("steal the vault drills", "Kasa matkaplarını çal."),
        ("steal the patrol routes", "Devriye rotalarını çal."),
        (
            "destroy the duggan shipments",
            "Duggan sevkiyatlarını yok et.",
        ),
        ("gas is being released", "Zehirli gaz salınıyor!"),
        // Business, Agency, Acid Lab, Salvage Yard, Cluckin' Bell & Garment Factory
        ("go to the warehouse", "Depoya git."),
        ("go to your bunker", "Sığınağına git."),
        ("go to your nightclub", "Gece Kulübüne git."),
        ("go to your arcade", "Atari Salonuna git."),
        ("go to your agency", "Ajansına git."),
        ("go to your auto shop", "Tamirhanene git."),
        ("go to your salvage yard", "Hurdalığına git."),
        ("go to your bail office", "Kefalet Bürone git."),
        ("go to your garment factory", "Konfeksiyon Fabrikana git."),
        ("go to the freakshop", "Freakshop'a git."),
        ("go to the acid lab", "Asit Laboratuvarına git."),
        ("enter your bunker", "Sığınağına gir."),
        ("enter your nightclub", "Gece Kulübüne gir."),
        ("enter your arcade", "Atari Salonuna gir."),
        ("enter your agency", "Ajansına gir."),
        ("enter the acid lab", "Asit Laboratuvarına gir."),
        ("source vehicle", "Araç temin et."),
        ("resupply mission", "Malzeme İkmali Görevi"),
        ("sell mission", "Satış Görevi"),
        ("security contract", "Güvenlik Sözleşmesi"),
        ("payphone hit", "Ankesörlü Telefon Suikastı"),
        ("tow truck service", "Çekici Hizmeti"),
        ("bounty target", "Ödül Hedefi"),
        ("business battle", "İşletme Savaşı"),
        // Freemode & Online notifications
        ("passive mode enabled", "Pasif Mod açıldı."),
        ("passive mode disabled", "Pasif Mod kapatıldı."),
        (
            "ghost organization activated",
            "Hayalet Organizasyon etkinleştirildi.",
        ),
        ("off the radar", "Radardan gizlendin."),
        ("you are now off the radar", "Artık radarda görünmüyorsun."),
        ("invite sent", "Davet gönderildi."),
        ("session full", "Oturum dolu."),
        ("connection lost", "Bağlantı kesildi."),
        ("saving successful", "Kayıt başarılı."),
        // Red Dead Redemption 2 / Red Dead Online idioms
        ("wanted dead or alive", "Aranıyor: Ölü ya da Diri"),
        ("mount your horse", "Atına bin."),
        ("follow dutch", "Dutch'ı takip et."),
        ("return to camp", "Kampa geri dön."),
        ("deliver the bounty", "Ödül hedefini teslim et."),
        (
            "capture the bounty target alive",
            "Ödül hedefini canlı yakala.",
        ),
        ("loot the bodies", "Cesetleri yağmala."),
        ("evade the law", "Kanun adamlarından kaç."),
        ("lose the law", "Kanun adamlarından kurtul."),
    ]
});

pub fn lookup_curated_idiom(en_text: &str) -> Option<String> {
    let key = normalize_key(en_text);
    for (k, v) in CURATED_EXACT.iter() {
        if key == *k {
            return Some((*v).to_string());
        }
    }
    None
}

/// Post-translation polish: fixes literal GTA mistranslations without breaking Turkish grammar.
static LITERAL_FIXES: Lazy<Vec<(&'static str, Regex, &'static str)>> = Lazy::new(|| {
    vec![
        (
            "Oppressor",
            Regex::new(r"(?i)\b(Baskıcı|Zalim|Ezen)\b").unwrap(),
            "Oppressor",
        ),
        (
            "Maze Bank",
            Regex::new(r"(?i)\bLabirent Bank(ası)?\b").unwrap(),
            "Maze Bank",
        ),
        (
            "Diamond Casino",
            Regex::new(r"(?i)\bElmas Kumarhane(si)?\b").unwrap(),
            "Diamond Casino",
        ),
        (
            "LS Customs",
            Regex::new(r"(?i)\bLS Gümrük(ü)?\b").unwrap(),
            "LS Customs",
        ),
        ("Sparrow", Regex::new(r"(?i)\bSerçe\b").unwrap(), "Sparrow"),
        (
            "Avenger",
            Regex::new(r"(?i)\bİntikamcı\b").unwrap(),
            "Avenger",
        ),
        (
            "Bad Sport",
            Regex::new(r"(?i)\bKötü Spor\b").unwrap(),
            "Kötü Oyuncu",
        ),
        (
            "Acid Lab",
            Regex::new(r"(?i)\bAsit Lab\b").unwrap(),
            "Asit Laboratuvarı",
        ),
        (
            "Passive Mode",
            Regex::new(r"(?i)\bPasif Modu\b").unwrap(),
            "Pasif Mod",
        ),
        (
            "Lose the Cops",
            Regex::new(r"(?i)\bPolisleri kaybet\b").unwrap(),
            "Polislerden kurtul",
        ),
        (
            "Scope out",
            Regex::new(r"(?i)\bkapsam dışı bırak\b").unwrap(),
            "keşif yap",
        ),
    ]
});

pub fn polish_translation(
    source_en: &str,
    translated_tr: &str,
    custom_glossary: &BTreeMap<String, String>,
) -> String {
    let mut work = translated_tr.trim().to_string();
    if work.is_empty() {
        return work;
    }
    let src_lower = source_en.to_lowercase();
    for (trigger, re, repl) in LITERAL_FIXES.iter() {
        if src_lower.contains(&trigger.to_lowercase()) {
            work = re.replace_all(&work, *repl).to_string();
        }
    }
    // Apply custom glossary only if the English term survived untranslated in output
    let mut sorted: Vec<(&String, &String)> = custom_glossary.iter().collect();
    sorted.sort_by_key(|a| std::cmp::Reverse(a.0.len()));
    for (en, tr) in sorted {
        if en.eq_ignore_ascii_case(tr) || !src_lower.contains(&en.to_lowercase()) {
            continue;
        }
        if let Ok(re) = Regex::new(&format!(r"(?i)\b{}\b", regex::escape(en))) {
            if re.is_match(&work) {
                work = re.replace_all(&work, tr.as_str()).to_string();
            }
        }
    }
    work.trim().to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpeakerInfo {
    pub name: &'static str,
    /// Win32 COLORREF (0x00BBGGRR)
    pub color_rgb: u32,
    pub gender: &'static str,
}

/// Detects GTA Online speaker prefix (`Lester:`, `Imani:`, `Pavel:`) for accent color & TTS gender.
pub fn detect_speaker(text: &str) -> Option<SpeakerInfo> {
    let trimmed = text.trim();
    let colon = trimmed.find(':')?;
    if !(2..=24).contains(&colon) {
        return None;
    }
    let prefix = trimmed[..colon].trim().to_lowercase();
    let speakers: &[(&str, &str, u32, &str)] = &[
        // Female characters
        ("imani", "Imani", 0x00D484F4, "female"), // pink-violet
        ("agatha", "Agatha", 0x009999FF, "female"), // coral
        ("ms. baker", "Ms. Baker", 0x009999FF, "female"),
        ("baker", "Baker", 0x009999FF, "female"),
        ("paige", "Paige", 0x00F8BD38, "female"), // sky cyan
        ("wendy", "Wendy", 0x0060D3FA, "female"), // warm yellow
        ("sessanta", "Sessanta", 0x0080DE4A, "female"), // emerald
        ("mimi", "Mimi", 0x00B672F4, "female"),
        ("bryony", "Bryony", 0x0060A5FA, "female"),
        ("jodi", "Jodi", 0x00D484F4, "female"),
        ("maude", "Maude", 0x0024BFFB, "female"),
        ("jenette", "Jenette", 0x009999FF, "female"),
        ("tracy", "Tracy", 0x00D484F4, "female"),
        ("amanda", "Amanda", 0x009999FF, "female"),
        // Male characters
        ("lester", "Lester", 0x0080DE4A, "male"), // emerald
        ("ljt", "LJT", 0x0080DE4A, "male"),
        ("pavel", "Pavel", 0x0024BFFB, "male"),       // gold
        ("franklin", "Franklin", 0x005EC522, "male"), // green
        ("lamar davis", "Lamar", 0x0016CCFA, "male"),
        ("lamar", "Lamar", 0x0016CCFA, "male"),
        ("trevor", "Trevor", 0x003C92FB, "male"),   // orange
        ("michael", "Michael", 0x00FAA560, "male"), // blue
        ("agent 14", "Agent 14", 0x00EED322, "male"), // cyan
        ("ron", "Ron", 0x007171F8, "male"),
        ("tony", "Tony", 0x00FC84C0, "male"), // lavender
        ("english dave", "English Dave", 0x0024BFFB, "male"),
        ("dave", "Dave", 0x0024BFFB, "male"),
        ("simeon", "Simeon", 0x003C92FB, "male"),
        ("martin", "Martin", 0x0060A5FA, "male"),
        ("madrazo", "Madrazo", 0x0060A5FA, "male"),
        ("miguel", "Miguel", 0x0060A5FA, "male"),
        ("el rubio", "El Rubio", 0x004444EF, "male"), // red
        ("gerald", "Gerald", 0x005EC522, "male"),
        ("vincent", "Vincent", 0x00FAA560, "male"),
        ("dax", "Dax", 0x0016CCFA, "male"),
        ("mutt", "Mutt", 0x0080DE4A, "male"),
        ("yusuf", "Yusuf", 0x0024BFFB, "male"),
        ("jamal", "Jamal", 0x00EED322, "male"),
        ("kdj", "KDJ", 0x003C92FB, "male"),
        ("avi", "Avi", 0x007171F8, "male"),
        // Red Dead Redemption 2 / Red Dead Online speakers
        ("sadie", "Sadie", 0x00D484F4, "female"),
        ("abigail", "Abigail", 0x009999FF, "female"),
        ("harriet", "Harriet", 0x0080DE4A, "female"),
        ("maggie", "Maggie", 0x0060A5FA, "female"),
        ("madam nazar", "Madam Nazar", 0x0024BFFB, "female"),
        ("arthur", "Arthur", 0x00FAA560, "male"),
        ("dutch", "Dutch", 0x004444EF, "male"),
        ("john", "John", 0x005EC522, "male"),
        ("hosea", "Hosea", 0x0024BFFB, "male"),
        ("charles", "Charles", 0x0080DE4A, "male"),
        ("micah", "Micah", 0x007171F8, "male"),
        ("cripps", "Cripps", 0x003C92FB, "male"),
    ];
    for &(pat, name, color_rgb, gender) in speakers {
        if prefix == pat {
            return Some(SpeakerInfo {
                name,
                color_rgb,
                gender,
            });
        }
    }
    None
}

fn is_protected_actor(name: &str) -> bool {
    let lower = name.trim().to_lowercase();
    matches!(
        lower.as_str(),
        "you"
            | "your"
            | "the"
            | "a"
            | "an"
            | "securoserv"
            | "merryweather"
            | "pegasus"
            | "mors"
            | "lspd"
            | "fib"
            | "iaa"
            | "police"
            | "cops"
            | "guards"
            | "enemies"
            | "player"
            | "players"
            | "team"
            | "crew"
            | "host"
            | "boss"
            | "ceo"
            | "vip"
            | "president"
            | "associate"
            | "bodyguard"
            | "rival"
            | "mission"
            | "heist"
            | "system"
            | "rockstar"
            | "tip"
            | "alert"
            | "warning"
            | "help"
            | "info"
    ) || detect_speaker(&format!("{name}: x")).is_some()
}

/// Masks GTA Online player handles in `Chat` and `Feed` zones before sending text to cloud translators
/// (privacy protection: preserves known GTA NPCs and `"You"` while replacing online player names with `[Oyuncu]`).
pub fn mask_online_player_names(text: &str, zone_key: &str) -> String {
    if zone_key != "Chat" && zone_key != "Feed" {
        return text.to_string();
    }
    let lines: Vec<String> = text
        .lines()
        .map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                return String::new();
            }
            if let Some(caps) = RE_CHAT_PREFIX.captures(trimmed) {
                let tag = caps.get(1).map(|m| m.as_str()).unwrap_or("");
                let actor = caps.get(2).map(|m| m.as_str()).unwrap_or("");
                let rest = caps.get(3).map(|m| m.as_str()).unwrap_or("");
                if !is_protected_actor(actor) {
                    return format!("{tag}[Oyuncu]:{rest}");
                }
                return trimmed.to_string();
            }
            if let Some(caps) = RE_FEED_TWO_PLAYERS.captures(trimmed) {
                let a = caps.get(1).map(|m| m.as_str()).unwrap_or("");
                let verb = caps.get(2).map(|m| m.as_str()).unwrap_or("");
                let b = caps.get(3).map(|m| m.as_str()).unwrap_or("");
                let punct = caps.get(4).map(|m| m.as_str()).unwrap_or("");
                let a_out = if is_protected_actor(a) { a } else { "[Oyuncu]" };
                let b_out = if is_protected_actor(b) { b } else { "[Oyuncu]" };
                return format!("{a_out} {verb} {b_out}{punct}");
            }
            if let Some(caps) = RE_FEED_ONE_PLAYER.captures(trimmed) {
                let actor = caps.get(1).map(|m| m.as_str()).unwrap_or("");
                let rest = caps.get(2).map(|m| m.as_str()).unwrap_or("");
                if !is_protected_actor(actor) {
                    return format!("[Oyuncu] {rest}");
                }
            }
            trimmed.to_string()
        })
        .collect();
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn similarity_catches_ocr_jitter() {
        assert!(text_similarity("Go to Davis.", "Go to Dav1s") >= 0.85);
        assert!(text_similarity("Go to Davis.", "Go to the warehouse.") < 0.55);
    }

    #[test]
    fn sanitizer_cleans_and_blocks_3d_noise() {
        assert_eq!(
            sanitize_and_validate_ocr("| Go to Davis. l", "Subtitle", false).as_deref(),
            Some("Go to Davis.")
        );
        assert_eq!(
            sanitize_and_validate_ocr(
                "Press E to access the Heist Planning Board.",
                "TopLeft",
                false
            )
            .as_deref(),
            Some("Press E to access the Heist Planning Board.")
        );
        for noise in [
            "III vV mM",
            "142 MPH",
            "$1,240,500",
            "xX_K1ll3r_Xx",
            "W M N E",
            "24/7",
            "LSPD 4021",
        ] {
            assert!(
                sanitize_and_validate_ocr(noise, "Subtitle", false).is_none(),
                "should block {noise}"
            );
        }
        // Turkish echo protection
        assert!(
            sanitize_and_validate_ocr("Sığınağına malzeme teslim et.", "Subtitle", false).is_none()
        );
        // Pause menu protection
        assert!(
            sanitize_and_validate_ocr("ONLINE FRIENDS GALLERY SETTINGS", "TopLeft", false)
                .is_none()
        );
    }

    #[test]
    fn objective_vs_dialogue_detection() {
        assert!(is_mission_objective("Go to Davis.", "Davis'e git."));
        assert!(is_mission_objective(
            "Lose the Cops.",
            "Polislerden kurtul."
        ));
        assert!(!is_mission_objective(
            "Lester: Go to Davis right now.",
            "Lester: Hemen Davis'e git."
        ));
    }

    #[test]
    fn curated_idioms_and_polish_work() {
        assert!(CURATED_EXACT.len() >= 120);
        assert_eq!(
            lookup_curated_idiom("Lose the Cops.").as_deref(),
            Some("Polislerden kurtul.")
        );
        assert_eq!(
            lookup_curated_idiom("Scope out the island.").as_deref(),
            Some("Adada keşif yap.")
        );
        assert_eq!(
            lookup_curated_idiom("Enter the drainage tunnel.").as_deref(),
            Some("Drenaj tüneline gir.")
        );
        assert_eq!(
            lookup_curated_idiom("Payphone Hit").as_deref(),
            Some("Ankesörlü Telefon Suikastı")
        );
        let g = BTreeMap::new();
        assert_eq!(
            polish_translation("Destroy the Oppressor.", "Baskıcı'yı yok et.", &g),
            "Oppressor'yı yok et."
        );
    }

    #[test]
    fn speaker_color_and_gender_detection() {
        let imani = detect_speaker("Imani: Check the agency laptop.").unwrap();
        assert_eq!(imani.gender, "female");
        assert_eq!(imani.name, "Imani");
        let agatha = detect_speaker("Ms. Baker: Thanks for handling that.").unwrap();
        assert_eq!(agatha.gender, "female");
        let pavel = detect_speaker("Pavel: Kapitan, the Kosatka is ready.").unwrap();
        assert_eq!(pavel.gender, "male");
        assert_eq!(pavel.name, "Pavel");
        let ljt = detect_speaker("LJT: Supplies are running low.").unwrap();
        assert_eq!(ljt.gender, "male");
        assert!(detect_speaker("Go to Davis.").is_none());
    }

    #[test]
    fn masks_online_player_names_in_chat_and_feed_only() {
        assert_eq!(
            mask_online_player_names("xX_Shadow99_Xx: anyone for cayo?", "Chat"),
            "[Oyuncu]: anyone for cayo?"
        );
        assert_eq!(
            mask_online_player_names("[ALL] ProGamer_TR: friendly dont shoot", "Chat"),
            "[ALL] [Oyuncu]: friendly dont shoot"
        );
        assert_eq!(
            mask_online_player_names("NoobSlayer_42 killed TurboAli99.", "Feed"),
            "[Oyuncu] killed [Oyuncu]."
        );
        assert_eq!(
            mask_online_player_names("You killed Tryhard_01.", "Feed"),
            "You killed [Oyuncu]."
        );
        assert_eq!(
            mask_online_player_names("DarkKnight_99 left.", "Feed"),
            "[Oyuncu] left."
        );
        // Preserves GTA NPCs and never touches Subtitle zone
        assert_eq!(
            mask_online_player_names("Lester: Go to the arcade.", "Chat"),
            "Lester: Go to the arcade."
        );
        assert_eq!(
            mask_online_player_names("xX_Shadow99_Xx: hello", "Subtitle"),
            "xX_Shadow99_Xx: hello"
        );
    }

    #[test]
    fn multi_language_ocr_validation_and_scoring_work() {
        assert_eq!(
            sanitize_and_validate_ocr_lang("おはようございます", "Subtitle", false, false)
                .as_deref(),
            Some("おはようございます")
        );
        assert_eq!(
            sanitize_and_validate_ocr_lang("Добро пожаловать в игру.", "Subtitle", false, false)
                .as_deref(),
            Some("Добро пожаловать в игру.")
        );
        assert!(sanitize_and_validate_ocr_lang("12345 !!!", "Subtitle", false, false).is_none());
        let good_score = score_ocr_quality("Lester: Go to the warehouse now.", true);
        let bad_score = score_ocr_quality("L3st3r: G0 t0 th3 wrhse", true);
        assert!(good_score > bad_score);
    }

    #[test]
    fn char_error_rate_computes_levenshtein_ratio() {
        assert_eq!(char_error_rate("", ""), 0.0);
        assert_eq!(char_error_rate("Go to Davis.", "Go to Davis."), 0.0);
        let cer = char_error_rate("Go to Davis.", "Go to Dav1s.");
        assert!((cer - (1.0 / 12.0)).abs() < 0.001, "cer={cer}");
        assert_eq!(char_error_rate("abcd", "wxyz"), 1.0);
    }

    #[test]
    fn gta_quality_regression_corpus_passes() {
        #[derive(serde::Deserialize)]
        struct Corpus {
            valid: Vec<String>,
            noise: Vec<String>,
            objectives: Vec<String>,
            dialogue: Vec<String>,
        }
        let corpus: Corpus = serde_json::from_str(include_str!("../tests/data/gta_corpus.json"))
            .expect("valid gta_corpus.json");
        assert!(corpus.valid.len() >= 25);
        assert!(corpus.noise.len() >= 25);
        assert!(corpus.objectives.len() >= 25);
        assert!(corpus.dialogue.len() >= 25);

        for line in &corpus.valid {
            let cleaned = sanitize_and_validate_ocr(line, "Subtitle", false)
                .unwrap_or_else(|| panic!("valid line rejected by sanitizer: {line:?}"));
            let q = score_ocr_quality(&cleaned, true);
            assert!(
                q >= 0.50,
                "valid line scored below default ocr_min_quality (0.50): {line:?} -> {q:.3}"
            );
        }
        for line in &corpus.noise {
            assert!(
                sanitize_and_validate_ocr(line, "Subtitle", false).is_none(),
                "noise line passed sanitizer unexpectedly: {line:?}"
            );
        }
        for line in &corpus.objectives {
            assert!(
                is_mission_objective(line, ""),
                "objective not classified as objective: {line:?}"
            );
        }
        for line in &corpus.dialogue {
            assert!(
                !is_mission_objective(line, ""),
                "dialogue misclassified as objective: {line:?}"
            );
        }
    }
}
