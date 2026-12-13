package forge.card;

import forge.CardStorageReader;
import forge.StaticData;
import forge.item.PaperCard;
import forge.localinstance.properties.ForgeConstants;

import java.util.TreeSet;

public class PrintingTrace extends CardMockTestCase {
    private void localImages() {
        String path = System.getenv("FORGE_TRACE_IMAGES");
        if (path == null) return;
        imageKeysMock.close();
        imageKeysMock = null;
        forge.ImageKeys.initializeDirs(path + java.io.File.separator, java.util.Map.of(), "", "", "", "", "", "", "");
        var data = new StaticData(new CardStorageReader(ForgeConstants.CARD_DATA_DIR, null, false),
                null, ForgeConstants.EDITIONS_DIR, ForgeConstants.USER_CUSTOM_EDITIONS_DIR,
                ForgeConstants.BLOCK_DATA_DIR, "Latest Art All Editions", false, true);
        useStaticData(data);
        var db = data.getCommonCards();
        var set = data.getEditions().get("FEM");
        for (int art : new int[]{-1, 1, 2, 3, 4}) {
            PaperCard c = db.getCardFromSet("Hymn to Tourach", set, art, null, false);
            System.out.printf("LOOKUP\timage\t%d\t%s\t%d\t%s\t%b\t%b%n",
                    art, c.getEdition(),c.getArtIndex(),c.getCollectorNumber(),forge.ImageKeys.hasImage(c),c.hasImage());
        }
        var dragon = db.getCard("Shivan Dragon");
        System.out.printf("LOOKUP\tno-image\t%s\t%b\t%b%n",dragon.getName(),forge.ImageKeys.hasImage(dragon),dragon.hasImage());
    }
    private static void lookups(CardDb db) {
        for (String set : java.util.List.of("J21", "FEM", "LEA", "TMP", "tmp")) {
            var sets = java.util.List.of(set);
            var printed = db.wasPrintedInSets(sets);
            var legal = db.isLegal(sets);
            for (String name : java.util.List.of("Counterspell", "Hymn to Tourach", "Shivan Dragon", "Swords to Plowshares",
                                                "Stormfront Pegasus", "Light of Hope", "Jodah, the Unifier",
                                                "SpongeBob SquarePants", "Fire", "Fire // Ice", "Ironfang")) {
                var copies = db.getAllCardsNoAlt(name);
                System.out.println("LOOKUP\tsets\t" + set + "\t" + name + "\t" + copies.size() + "\t" +
                    copies.stream().filter(printed).count() + "\t" + copies.stream().filter(legal).count());
            }
        }
        for (boolean preferred : new boolean[]{false,true}) {
            if (preferred && !db.setPreferredArt("Island","MIR",3)) throw new AssertionError("preferred Island");
            for (String request : java.util.List.of("Island", "Island+", "Island|TMP|1", "Hymn to Tourach|FEM|[589b]",
                    "Counterspell|3ED|4","AEther baRRIER|nms","Fire // Ice","Afflicted Deserter // Werewolf Ransacker","Werewolf Ransacker")) {
                PaperCard card = db.getCard(request);
                System.out.println("LOOKUP\trequest\t" + preferred + "\t" + request + "\t" + (card==null ? "-" :
                    String.join("|",card.getName(),card.getEdition(),String.valueOf(card.getArtIndex()),card.getCollectorNumber(),String.valueOf(card.isFoil()))));
            }
        }
    }

    public static void main(String[] args) throws Exception {
        PrintingTrace runner = new PrintingTrace();
        try {
            runner.initMocks();
            StaticData data = StaticData.instance();
            if (args.length == 1 && args[0].equals("--include-nonlegal")) {
                data = new StaticData(new CardStorageReader(ForgeConstants.CARD_DATA_DIR, null, false),
                        null, ForgeConstants.EDITIONS_DIR, ForgeConstants.USER_CUSTOM_EDITIONS_DIR,
                        ForgeConstants.BLOCK_DATA_DIR, "Latest Art All Editions", true, true);
            }
            if (args.length == 1 && args[0].equals("--lookup")) {
                lookups(data.getCommonCards());
                runner.localImages();
                return;
            }
            for (CardDb db : new CardDb[] {data.getCommonCards(), data.getVariantCards()}) {
                if (args.length == 1 && args[0].equals("--art")) {
                    TreeSet<String> names = new TreeSet<>();
                    for (PaperCard card : db.getAllCards()) names.add(card.getName());
                    for (CardDb.CardArtPreference preference : CardDb.CardArtPreference.values()) {
                        for (String name : names) {
                            PaperCard card = db.getCardFromEditions(name, preference);
                            String choice = card == null ? "NONE" : String.join("\t", card.getEdition(),
                                    String.valueOf(card.getArtIndex()), card.getCollectorNumber());
                            System.out.println(String.join("\t", "ART", preference.name(), name, choice));
                        }
                    }
                    continue;
                }
                for (PaperCard card : db.getAllCards()) {
                    System.out.println("PRINT\t" + String.join("\t", card.getName(), card.getEdition(),
                            card.getCollectorNumber(), String.valueOf(card.getArtIndex()), card.getArtist(),
                            card.getRarity().toString(), card.getDisplayName()));
                }
            }
        } finally {
            runner.releaseMocks();
        }
    }
}
