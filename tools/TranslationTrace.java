package forge.ai;

import forge.localinstance.properties.ForgeConstants;
import forge.util.CardTranslation;
import java.util.List;

/** Render complete activated abilities from real game cards after loading each translation. */
public final class TranslationTrace extends AITest {
    private void trace() {
        initializeModel();
        for (String language : List.of("en-US", "de-DE", "es-ES", "fr-FR", "it-IT", "pt-BR", "zh-CN", "ja-JP", "ko-KR")) {
            CardTranslation.preloadTranslation(language, ForgeConstants.LANG_DIR);
            var player = initAndCreateGame().getPlayers().get(1);
            for (String name : List.of("Pemmin's Aura", "Opal-Eye, Konda's Yojimbo", "Freed from the Real", "Keen-Eyed Curator", "Withered Wretch", "Griselbrand", "Elvish Spirit Guide", "Sakura-Tribe Elder", "Mogg Fanatic", "Chromatic Sphere", "Phyrexian Altar", "Bloodstained Mire", "Lotus Petal", "Undercity Informer")) {
                int index = 0;
                for (var ability : addCard(name, player).getSpellAbilities()) {
                    if (ability.isActivatedAbility()) {
                        String text = ability.toUnsuppressedString().replace("\r","\\r").replace("\n","\\n");
                        System.out.println(String.join("\t","TEXT",language,name,String.valueOf(index++),text));
                    }
                }
            }
        }
    }
    public static void main(String[] args) {
        try {
            new TranslationTrace().trace();
            System.exit(0);
        } catch (Throwable e) {
            e.printStackTrace();
            System.exit(1);
        }
    }
}
