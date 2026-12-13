package forge.card;

import forge.item.PaperCard;
import forge.model.FModel;
import java.nio.file.Files;
import java.nio.file.Path;

public final class LazyPrintTrace extends CardDbLazyCardLoadingCardMockTestCase {
    private void trace(Path fixture) throws Exception {
        initMocks();
        try {
            var db = FModel.getMagicDb();
            int step = 0;
            for (String line : Files.readAllLines(fixture)) {
                String[] fields = line.split("\\|");
                String value = "";
                PaperCard paper = null;
                switch (fields[0]) {
                    case "load" -> db.attemptToLoadCard(fields[1], fields[2]);
                    case "reset" -> db.resetLazyLoadedCards();
                    case "all" -> db.ensureAllCardsLoaded();
                    case "has" -> value = Boolean.toString(cardDb.contains(fields[1]));
                    case "get" -> paper = fields.length == 2 ? cardDb.getCard(fields[1]) : cardDb.getCard(fields[1],fields[2]);
                    case "set" -> paper = cardDb.getCardFromSet(fields[1], db.getCardEdition(fields[2]), false);
                    default -> throw new IllegalArgumentException(line);
                }
                if (paper != null) value = paper.getName() + "|" + paper.getEdition() + "|" + paper.getCollectorNumber();
                System.out.println(String.join("\t","LAZY",String.valueOf(step++),line,value));
            }
        } finally {
            releaseMocks();
        }
    }
    public static void main(String[] args) {
        try {
            new LazyPrintTrace().trace(Path.of(args[0]));
            System.exit(0);
        } catch (Throwable e) {
            e.printStackTrace();
            System.exit(1);
        }
    }
}
