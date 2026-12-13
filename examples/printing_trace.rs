//! A machine-readable inventory for comparison with the pinned Java card database.
use forge_native::{catalog::Catalog, printing::PrintDb};
use std::io::{self, Write};

fn lookups(db: &PrintDb, out: &mut impl Write) -> io::Result<()> {
    use forge_native::printing::{ArtView, Preference};
    for set in ["J21", "FEM", "LEA", "TMP", "tmp"] {
        let printed = db.printed_in_sets(&[set]);
        let legal = db.legal_in_sets(&[set]);
        for name in [
            "Counterspell",
            "Hymn to Tourach",
            "Shivan Dragon",
            "Swords to Plowshares",
            "Stormfront Pegasus",
            "Light of Hope",
            "Jodah, the Unifier",
            "SpongeBob SquarePants",
            "Fire",
            "Fire // Ice",
            "Ironfang",
        ] {
            let copies: Vec<_> = db.rules_prints(name).collect();
            writeln!(
                out,
                "LOOKUP\tsets\t{set}\t{name}\t{}\t{}\t{}",
                copies.len(),
                copies.iter().filter(|p| printed(p)).count(),
                copies.iter().filter(|p| legal(p)).count()
            )?;
        }
    }
    let mut view = ArtView::new(db, Preference::Latest);
    for preferred in [false, true] {
        if preferred {
            assert!(view.set_preferred_art("Island", "MIR", 3));
        }
        for request in [
            "Island",
            "Island+",
            "Island|TMP|1",
            "Hymn to Tourach|FEM|[589b]",
            "Counterspell|3ED|4",
            "AEther baRRIER|nms",
            "Fire // Ice",
            "Afflicted Deserter // Werewolf Ransacker",
            "Werewolf Ransacker",
        ] {
            let card = view.get_card(Some(request)).map_or_else(
                || "-".to_string(),
                |p| {
                    format!(
                        "{}|{}|{}|{}|{}",
                        p.print.name, p.edition.code, p.print.art, p.print.collector, p.foil
                    )
                },
            );
            writeln!(out, "LOOKUP\trequest\t{preferred}\t{request}\t{card}")?;
        }
    }
    Ok(())
}
fn main() -> Result<(), String> {
    let cards = Catalog::installed()?;
    let include_nonlegal = std::env::args().skip(1).any(|s| s == "--include-nonlegal");
    let mut db = PrintDb::with_options(
        &forge_native::catalog::forge_home().join("res/editions"),
        &cards,
        include_nonlegal,
        true,
    )?;
    let mut out = io::BufWriter::new(io::stdout().lock());
    if std::env::args().skip(1).any(|s| s == "--lookup") {
        lookups(&db, &mut out).map_err(|e| e.to_string())?;
        if let Some(path) = std::env::var_os("FORGE_TRACE_IMAGES") {
            db.set_card_picture_directory(path);
            for art in [-1, 1, 2, 3, 4] {
                let c = db
                    .from_set(
                        "Hymn to Tourach",
                        "FEM",
                        usize::try_from(art).ok(),
                        None,
                        false,
                    )
                    .ok_or("missing Hymn")?;
                writeln!(
                    out,
                    "LOOKUP\timage\t{art}\t{}\t{}\t{}\t{}\t{}",
                    c.edition.code,
                    c.print.art,
                    c.print.collector,
                    db.image_available(c),
                    c.has_image(&db)
                )
                .map_err(|e| e.to_string())?;
            }
            let dragon = db.request("Shivan Dragon").ok_or("missing Shivan Dragon")?;
            writeln!(
                out,
                "LOOKUP\tno-image\t{}\t{}\t{}",
                dragon.print.name,
                db.image_available(dragon),
                dragon.has_image(&db)
            )
            .map_err(|e| e.to_string())?;
        }
        return out.flush().map_err(|e| e.to_string());
    }
    if std::env::args().any(|s| s == "--art") {
        use forge_native::printing::{Preference::*, Selection};
        let names: std::collections::BTreeSet<_> =
            db.prints.iter().map(|p| p.name.as_str()).collect();
        for (pref, code) in [
            (Latest, "LATEST_ART_ALL_EDITIONS"),
            (LatestRegular, "LATEST_ART_CORE_EXPANSIONS_REPRINT_ONLY"),
            (Original, "ORIGINAL_ART_ALL_EDITIONS"),
            (OriginalRegular, "ORIGINAL_ART_CORE_EXPANSIONS_REPRINT_ONLY"),
            (OriginalBlack, "ORIGINAL_ART_BLACK_BORDER_ALL_EDITIONS"),
            (
                OriginalBlackRegular,
                "ORIGINAL_ART_BLACK_BORDER_CORE_EXPANSIONS_REPRINT_ONLY",
            ),
        ] {
            for &name in &names {
                match db.select(
                    name,
                    Selection {
                        preference: Some(pref),
                        ..Default::default()
                    },
                ) {
                    Some(p) => writeln!(
                        out,
                        "ART\t{code}\t{name}\t{}\t{}\t{}",
                        p.edition.code, p.print.art, p.print.collector
                    ),
                    None => writeln!(out, "ART\t{code}\t{name}\tNONE"),
                }
                .map_err(|e| e.to_string())?;
            }
        }
        return out.flush().map_err(|e| e.to_string());
    }
    for p in &db.prints {
        let display = if p.flavor_name.is_empty() {
            &p.name
        } else {
            &p.flavor_name
        };
        writeln!(
            out,
            "PRINT\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            p.name,
            db.edition_of(p).code,
            p.collector,
            p.art,
            p.artist,
            p.rarity,
            display
        )
        .map_err(|e| e.to_string())?;
    }
    out.flush().map_err(|e| e.to_string())
}
