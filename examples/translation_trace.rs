//! Render the same language switches, game cards and activated abilities as TranslationTrace.
use forge_native::{catalog::Catalog, translation::CardTranslations};

fn main() -> Result<(), String> {
    let db = Catalog::installed()?;
    let printings = forge_native::printing::PrintDb::installed(&db)?;
    for locale in [
        "en-US", "de-DE", "es-ES", "fr-FR", "it-IT", "pt-BR", "zh-CN", "ja-JP", "ko-KR",
    ] {
        let mut bundle = CardTranslations::installed(locale)?;
        for name in [
            "Pemmin's Aura",
            "Opal-Eye, Konda's Yojimbo",
            "Freed from the Real",
            "Keen-Eyed Curator",
            "Withered Wretch",
            "Griselbrand",
            "Elvish Spirit Guide",
            "Sakura-Tribe Elder",
            "Mogg Fanatic",
            "Chromatic Sphere",
            "Phyrexian Altar",
            "Bloodstained Mire",
            "Lotus Petal",
            "Undercity Informer",
        ] {
            for (i, s) in bundle
                .activated_texts(
                    db.get(name).ok_or_else(|| format!("missing {name}"))?,
                    &printings,
                )?
                .iter()
                .enumerate()
            {
                let text = s.replace('\r', "\\r").replace('\n', "\\n");
                println!("TEXT\t{locale}\t{name}\t{i}\t{text}");
            }
        }
    }
    Ok(())
}
