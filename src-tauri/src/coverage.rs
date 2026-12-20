//! Season passes, upgrades and bundles that are already covered by DLCs the user owns.
//!
//! Steam does not say which DLCs a season pass contains (its package lists only the pass itself),
//! so coverage is decided from evidence and is deliberately conservative. A pass is "covered" only
//! when all of these hold:
//! - every other DLC of the game (soundtracks, games and demos aside) is owned, other passes and
//!   bundles included;
//! - its store description names at least two regular DLCs of the game (not passes or
//!   soundtracks), by a distinctive name, not a generic word like "pack" or "bonus";
//! - it costs at least the full price of each DLC it names (a cheap upgrade ticket that mentions an
//!   expansion does not contain it).
//!
//! Anything less keeps the pass in the list.

/// Words that mark an item as a candidate pass/upgrade/bundle (English and pt-BR). Only picks which
/// items are checked; the evidence rules in `covered_by` decide. Kept narrow ("edition", "pack",
/// "collection" would select hundreds of plain DLCs, e.g. every Rocksmith song).
const PASS_WORDS: &[&str] = &[
    "pass",
    "passe",
    "upgrade",
    "melhoria",
    "deluxe",
    "bundle",
    "complete",
    "completo",
    "completa",
    "digital content",
    "conteudo digital",
];

/// Lowercase, accents folded, every non-alphanumeric run turned into one space, padded with spaces
/// so whole-word matching is a plain `contains(" word ")`.
pub fn normalize(s: &str) -> String {
    let s = decode_entities(s).replace('&', " and ");
    let mut out = String::from(" ");
    let mut space = true;
    for c in s.chars().flat_map(char::to_lowercase) {
        let c = fold(c);
        if c.is_alphanumeric() {
            out.push(c);
            space = false;
        } else if !space {
            out.push(' ');
            space = true;
        }
    }
    if !space {
        out.push(' ');
    }
    out
}

/// The few HTML entities Steam descriptions and names use.
fn decode_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

fn fold(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        other => other,
    }
}

/// True when the name looks like a season pass, upgrade, edition or bundle.
pub fn is_pass_like(name: &str) -> bool {
    let n = normalize(name);
    PASS_WORDS.iter().any(|w| n.contains(&format!(" {w} ")))
}

/// One DLC of the game, as seen for coverage (names should be in the description's language).
#[derive(Debug, Clone)]
pub struct Sibling {
    pub appid: u32,
    pub name: String,
    pub kind: String,
    pub owned: bool,
    /// Full (undiscounted) price in cents, when the store sells it.
    pub price: Option<i64>,
}

/// Part of a DLC name that identifies it inside a description: the name without the game's name.
/// None when what is left is too short to be a reliable match.
fn distinctive(name: &str, game: &str) -> Option<String> {
    let n = normalize(name);
    let g = normalize(game);
    // Both are space-padded, so this removes the game name only as whole words.
    let rest = if g.trim().is_empty() {
        n
    } else {
        n.replace(&g, " ")
    };
    let rest = normalize(&rest);
    let words: Vec<&str> = rest.split_whitespace().collect();
    // A leftover made only of generic words ("Bonus Pack", "Skins") appears in any description.
    let specific = words
        .iter()
        .any(|w| w.chars().count() >= 4 && !GENERIC.contains(w));
    (specific && rest.trim().chars().count() >= 4).then_some(rest)
}

/// Words that say nothing about which DLC is meant.
const GENERIC: &[&str] = &[
    "pack",
    "packs",
    "bonus",
    "content",
    "skin",
    "skins",
    "costume",
    "costumes",
    "outfit",
    "outfits",
    "expansion",
    "expansions",
    "edition",
    "extra",
    "extras",
    "item",
    "items",
    "set",
    "sets",
    "dlc",
    "soundtrack",
    "music",
    "digital",
    "deluxe",
    "season",
    "pass",
    "passe",
    "bundle",
    "upgrade",
    "weapon",
    "weapons",
    "mission",
    "missions",
    "map",
    "maps",
    "mode",
    "character",
    "characters",
    "theme",
    "themes",
    "avatar",
    "avatars",
    "wallpaper",
    "wallpapers",
    "artbook",
    "book",
    "kit",
    "unlock",
    "booster",
    "boost",
    "starter",
    "premium",
    "ultimate",
    "complete",
    "gold",
    "silver",
    "collection",
    "vol",
    "volume",
    "part",
    "chapter",
    "episode",
    "story",
    "new",
    "free",
    "with",
    "from",
    "that",
    "this",
    "your",
    "pacote",
    "conteudo",
    "melhoria",
    "temporada",
    "traje",
    "trajes",
];

/// Siblings that could be content of a pass (games, demos, editions and the pass itself aside).
fn candidates(pass_appid: u32, siblings: &[Sibling]) -> Vec<&Sibling> {
    siblings
        .iter()
        .filter(|s| {
            s.appid != pass_appid && !matches!(s.kind.as_str(), "game" | "demo" | "edition")
        })
        .collect()
}

/// Evidence shared by `covered_by` and `named_contents`: the regular DLCs (not passes or
/// soundtracks) the description names by a distinctive name; at least two, and the pass must cost
/// at least the full price of each.
fn named_regular<'a>(
    pass_price: i64,
    desc: &str,
    game: &str,
    others: &[&'a Sibling],
) -> Option<Vec<&'a Sibling>> {
    let mentioned: Vec<&Sibling> = others
        .iter()
        .copied()
        .filter(|s| s.kind != "music" && !is_pass_like(&s.name))
        .filter(|s| distinctive(&s.name, game).is_some_and(|d| desc.contains(&d)))
        .collect();
    if mentioned.len() < 2 {
        return None;
    }
    // A pass contains what it names only if it costs at least as much as each named DLC.
    if mentioned
        .iter()
        .any(|s| s.price.is_some_and(|p| p > pass_price))
    {
        return None;
    }
    Some(mentioned)
}

/// Names of the owned DLCs that cover `pass_appid`, or None when the pass is not provably covered.
///
/// `siblings` is every DLC of the game (owned or not, the pass itself may be among them);
/// `pass_price` is the pass's full price in cents in the same currency as the siblings' prices.
pub fn covered_by(
    pass_appid: u32,
    pass_price: Option<i64>,
    description: &str,
    game: &str,
    siblings: &[Sibling],
) -> Option<Vec<String>> {
    let pass_price = pass_price.filter(|p| *p > 0)?;
    let desc = normalize(description);
    let others = candidates(pass_appid, siblings);
    let named = |s: &Sibling| distinctive(&s.name, game).is_some_and(|d| desc.contains(&d));
    // Anything not owned might be part of the pass: no verdict. Soundtracks only block if named.
    if others
        .iter()
        .any(|s| !s.owned && (s.kind != "music" || named(s)))
    {
        return None;
    }
    let mentioned = named_regular(pass_price, &desc, game, &others)?;
    Some(mentioned.iter().map(|s| s.name.clone()).collect())
}

/// Wording (normalized) that says a named DLC is not part of the pass.
const NOT_INCLUDED: &[&str] = &[
    " does not include ",
    " do not include ",
    " not included ",
    " sold separately ",
    " excludes ",
    " nao inclui ",
    " nao incluso ",
    " vendido separadamente ",
    " vendidos separadamente ",
];

/// Appids of the regular DLCs the pass description names (owned or not), under the same evidence
/// rules as `covered_by` except that other DLCs may be unowned or unknown. None when fewer than
/// two are named or the pass is cheaper than one of them.
pub fn named_contents(
    pass_appid: u32,
    pass_price: Option<i64>,
    description: &str,
    game: &str,
    siblings: &[Sibling],
) -> Option<Vec<u32>> {
    let pass_price = pass_price.filter(|p| *p > 0)?;
    let desc = normalize(description);
    // "Sold separately" / "does not include" lists name DLCs the pass does not contain.
    if NOT_INCLUDED.iter().any(|p| desc.contains(p)) {
        return None;
    }
    let others = candidates(pass_appid, siblings);
    let mentioned = named_regular(pass_price, &desc, game, &others)?;
    Some(mentioned.iter().map(|s| s.appid).collect())
}

/// Strips Steam's BBCode tags (`[b]`, `[/list]`, `[url=...]`, `[*]`) so only readable text is
/// matched. A bracket that is not a tag (`[Hakon Bundle]`, a lone `[`) keeps its text.
pub fn strip_bbcode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('[') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        match after.find(']').filter(|&j| is_tag(&after[..j])) {
            Some(j) => {
                out.push(' ');
                rest = &after[j + 1..];
            }
            None => {
                out.push('[');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn is_tag(inner: &str) -> bool {
    let name = inner.strip_prefix('/').unwrap_or(inner);
    let name = name.split('=').next().unwrap_or_default();
    name == "*"
        || (!name.is_empty()
            && name.len() <= 10
            && name.chars().all(|c| c.is_ascii_alphanumeric())
            && name.chars().any(|c| c.is_ascii_alphabetic())
            && name == name.to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sib(appid: u32, name: &str, owned: bool) -> Sibling {
        Sibling {
            appid,
            name: name.into(),
            kind: "dlc".into(),
            owned,
            price: Some(1500),
        }
    }
    fn ost(appid: u32, name: &str) -> Sibling {
        Sibling {
            appid,
            name: name.into(),
            kind: "music".into(),
            owned: false,
            price: Some(500),
        }
    }
    const PASS: Option<i64> = Some(8999);

    // Shape of a real season pass description (fake ids): it names three DLCs sold separately.
    const DESC: &str = "Save 20% on all add-on content! Includes the [b]Valley of the Yetis[/b] campaign, \
        Overrun, a new PvP mode, plus Escape from Durgesh Prison.";

    fn far_cry() -> Vec<Sibling> {
        vec![
            sib(10, "Far Cry 4 Season Pass", false),
            sib(11, "Far Cry 4 - Valley of the Yetis", true),
            sib(12, "Far Cry 4 - Overrun", true),
            sib(13, "Far Cry 4 - Escape from Durgesh Prison", true),
            sib(14, "Far Cry 4 - Hurk Deluxe Pack", true),
        ]
    }

    #[test]
    fn normalizes_case_accents_and_punctuation() {
        assert_eq!(
            normalize("Far Cry® 4: Edição — Ouro!"),
            " far cry 4 edicao ouro "
        );
        assert_eq!(normalize(""), " ");
    }

    #[test]
    fn pass_like_names() {
        for n in [
            "Far Cry® 4 Season Pass",
            "DBZ - Passe de Temporada 2",
            "Dying Light - Standard To Enhanced Upgrade",
            "Back 4 Blood Ultimate Edition Digital Content",
            "Monster Hunter: World - Kit Deluxe",
            "Hakon Bundle",
        ] {
            assert!(is_pass_like(n), "{n}");
        }
        for n in [
            "Far Cry 4 - Valley of the Yetis",
            "Overrun",
            "Passenger Car Pack",
            "Compass Rose",
            "Rocksmith® 2014 Edition – Remastered – Song",
            "Collection - Ultimate Music Pack",
        ] {
            assert!(!is_pass_like(n), "{n}");
        }
    }

    #[test]
    fn covered_when_every_other_dlc_is_owned_and_the_description_names_them() {
        let by =
            covered_by(10, PASS, &strip_bbcode(DESC), "Far Cry 4", &far_cry()).expect("covered");
        assert_eq!(by.len(), 3);
        assert!(by.iter().any(|n| n.contains("Yetis")));
    }

    #[test]
    fn not_covered_when_any_other_dlc_is_missing_even_another_pass() {
        let mut s = far_cry();
        s.push(sib(15, "Far Cry 4 - Some Other Mission", false));
        assert_eq!(covered_by(10, PASS, DESC, "Far Cry 4", &s), None);
        let mut s = far_cry();
        s.push(sib(16, "Far Cry 4 - Weapon Bundle", false));
        assert_eq!(covered_by(10, PASS, DESC, "Far Cry 4", &s), None);
    }

    #[test]
    fn not_covered_without_named_content() {
        // Like a "Year 4 pass": its characters are not separate DLCs yet, so nothing is named.
        let s = vec![
            sib(11, "Game - Character A", true),
            sib(12, "Game - Character B", true),
        ];
        assert_eq!(
            covered_by(
                10,
                PASS,
                "Four additional characters and bonus tickets.",
                "Game",
                &s
            ),
            None
        );
    }

    #[test]
    fn a_cheap_item_that_mentions_expansions_does_not_contain_them() {
        // Real case: weapon upgrade tickets whose description mentions the expansion.
        let s = vec![
            sib(11, "Resident Evil 4 - Separate Ways", true),
            sib(12, "Resident Evil 4 - Mercenaries Mode", true),
        ];
        let desc = "Exclusive upgrade ticket. Cannot be used in Separate Ways or Mercenaries Mode.";
        assert_eq!(covered_by(10, Some(499), desc, "Resident Evil 4", &s), None);
        assert!(covered_by(10, PASS, desc, "Resident Evil 4", &s).is_some());
    }

    #[test]
    fn one_named_dlc_is_not_enough() {
        let s = vec![
            sib(11, "Game - Valley of the Yetis", true),
            sib(12, "Game - Other Thing", true),
        ];
        assert_eq!(
            covered_by(10, PASS, "Includes Valley of the Yetis.", "Game", &s),
            None
        );
    }

    #[test]
    fn generic_leftover_names_are_not_evidence() {
        let s = vec![
            sib(11, "Game - Bonus Pack", true),
            sib(12, "Game - Skins", true),
        ];
        let desc = "Includes a bonus pack, new skins and more.";
        assert_eq!(covered_by(10, PASS, desc, "Game", &s), None);
    }

    #[test]
    fn naming_an_owned_pass_is_not_evidence() {
        // "Year 2 Pass: requires the Season Pass; adds characters not sold separately."
        let s = vec![
            sib(11, "Game Season Pass", true),
            sib(12, "Game - Deluxe Upgrade", true),
            sib(13, "Game - Valley of the Yetis", true),
        ];
        let desc = "Requires the Season Pass and the Deluxe Upgrade. Adds 4 new characters.";
        assert_eq!(covered_by(10, PASS, desc, "Game", &s), None);
    }

    #[test]
    fn a_named_unowned_soundtrack_blocks() {
        let mut s = far_cry();
        s.push(ost(16, "Far Cry 4 Original Score Collection"));
        let desc = format!("{DESC} Also the Original Score Collection.");
        assert_eq!(covered_by(10, PASS, &desc, "Far Cry 4", &s), None);
    }

    #[test]
    fn unowned_games_demos_and_editions_listed_as_dlc_do_not_block() {
        let mut s = far_cry();
        s.push(Sibling {
            appid: 17,
            name: "Far Cry 4 Demo".into(),
            kind: "demo".into(),
            owned: false,
            price: None,
        });
        s.push(Sibling {
            appid: 18,
            name: "Far Cry 4 Standard Edition".into(),
            kind: "edition".into(),
            owned: false,
            price: None,
        });
        assert!(covered_by(10, PASS, DESC, "Far Cry 4", &s).is_some());
    }

    #[test]
    fn ampersands_and_entities_match_and() {
        let s = vec![
            sib(11, "Game - Rise & Fall", true),
            sib(12, "Game - Valley &amp; Yetis", true),
        ];
        let desc = "Includes Rise and Fall plus Valley and Yetis.";
        assert!(covered_by(10, PASS, desc, "Game", &s).is_some());
    }

    #[test]
    fn not_covered_without_a_price() {
        assert_eq!(covered_by(10, None, DESC, "Far Cry 4", &far_cry()), None);
        assert_eq!(covered_by(10, Some(0), DESC, "Far Cry 4", &far_cry()), None);
    }

    #[test]
    fn named_dlcs_without_a_price_do_not_block() {
        let mut s = far_cry();
        s[1].price = None;
        assert!(covered_by(10, PASS, DESC, "Far Cry 4", &s).is_some());
    }

    #[test]
    fn not_covered_when_the_game_has_only_soundtracks() {
        let s = vec![ost(11, "Game OST")];
        assert_eq!(
            covered_by(10, PASS, "Includes the Game OST.", "Game", &s),
            None
        );
    }

    #[test]
    fn unowned_soundtracks_do_not_block_coverage() {
        let mut s = far_cry();
        s.push(ost(16, "Far Cry 4 Soundtrack"));
        assert!(covered_by(10, PASS, DESC, "Far Cry 4", &s).is_some());
    }

    #[test]
    fn short_leftover_names_are_not_matched() {
        // "Far Cry 4 - Go" leaves "go": too short to be evidence.
        let s = vec![sib(11, "Far Cry 4 - Go", true)];
        assert_eq!(covered_by(10, PASS, "Go go go", "Far Cry 4", &s), None);
    }

    #[test]
    fn matches_whole_words_only() {
        let s = vec![sib(11, "Game - Yeti", true)];
        assert_eq!(
            covered_by(10, PASS, "Valley of the Yetis", "Game", &s),
            None
        );
    }

    #[test]
    fn named_contents_lists_named_dlcs_even_when_unowned() {
        let mut s = far_cry();
        s[1].owned = false;
        s[2].owned = false;
        s.push(sib(15, "Far Cry 4 - Some Other Mission", false));
        let ids = named_contents(10, PASS, &strip_bbcode(DESC), "Far Cry 4", &s).expect("named");
        assert_eq!(ids, vec![11, 12, 13]);
        assert_eq!(covered_by(10, PASS, DESC, "Far Cry 4", &s), None);
    }

    #[test]
    fn named_contents_needs_two_names_and_a_pass_not_cheaper() {
        let s = vec![
            sib(11, "Game - Valley of the Yetis", false),
            sib(12, "Game - Other Thing", false),
        ];
        assert_eq!(
            named_contents(10, PASS, "Includes Valley of the Yetis.", "Game", &s),
            None
        );
        let s = far_cry();
        assert_eq!(named_contents(10, Some(1000), DESC, "Far Cry 4", &s), None);
        assert_eq!(named_contents(10, None, DESC, "Far Cry 4", &s), None);
    }

    #[test]
    fn named_contents_rejects_not_included_wording() {
        let s = far_cry();
        let desc = format!("{DESC} Valley of the Yetis is sold separately.");
        assert_eq!(named_contents(10, PASS, &desc, "Far Cry 4", &s), None);
        let desc = "Does not include Valley of the Yetis or Hurk Deluxe Pack.";
        assert_eq!(named_contents(10, PASS, desc, "Far Cry 4", &s), None);
    }

    #[test]
    fn named_contents_never_counts_passes_or_soundtracks() {
        let s = vec![
            sib(11, "Game Season Pass", false),
            sib(12, "Game - Deluxe Upgrade", false),
            ost(13, "Game - Valley of the Yetis Score"),
            sib(14, "Game - Valley of the Yetis", false),
        ];
        let desc = "Requires the Season Pass and the Deluxe Upgrade. Valley of the Yetis Score.";
        assert_eq!(named_contents(10, PASS, desc, "Game", &s), None);
    }

    #[test]
    fn strips_bbcode_tags() {
        assert_eq!(
            normalize(&strip_bbcode("[h2]Hi[/h2][list][*]Overrun[/list]")),
            " hi overrun "
        );
        assert_eq!(
            normalize(&strip_bbcode(
                "[url=https://x.y/z]Overrun[/url] [img]{STEAM}/a.png[/img]"
            )),
            " overrun steam a png "
        );
    }

    #[test]
    fn keeps_text_in_brackets_that_are_not_tags() {
        assert_eq!(
            normalize(&strip_bbcode("Includes [Hakon Bundle] and [ more")),
            " includes hakon bundle and more "
        );
    }
}
