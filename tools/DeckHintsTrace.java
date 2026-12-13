package forge.ai;

import forge.StaticData;
import forge.card.DeckHints;
import forge.item.PaperCard;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;

/** Compare the ordered, weighted candidate list for each group in a mixed printing pool. */
public final class DeckHintsTrace extends AITest {
    private void trace(Path fixture) throws Exception {
        initializeModel();
        List<PaperCard> pool = new ArrayList<>();
        boolean filters = false;
        String locale = "en-US";
        for (String line : Files.readAllLines(fixture)) {
            if (line.equals("[Cards]")) continue;
            if (line.equals("[Filters]")) { filters = true; continue; }
            if (filters && line.startsWith("[")) {
                locale = line.substring(1, line.length() - 1);
                forge.util.CardTranslation.preloadTranslation(locale, forge.localinstance.properties.ForgeConstants.LANG_DIR);
                continue;
            }
            if (!filters) {
                PaperCard card = StaticData.instance().getCommonCards().getCard(line);
                if (card == null) throw new IllegalArgumentException("Unknown card " + line);
                pool.add(card);
                continue;
            }
            for (var entry : new DeckHints(line).filterByType(pool).entrySet()) {
                List<String> matches = new ArrayList<>();
                for (PaperCard card : entry.getValue()) matches.add(String.valueOf(pool.indexOf(card)));
                System.out.println(String.join("\t", "HINT", locale, line, entry.getKey().name(), String.join(",", matches)));
            }
        }
    }
    public static void main(String[] args) {
        try {
            new DeckHintsTrace().trace(Path.of(args[0]));
            System.exit(0);
        } catch (Throwable e) {
            e.printStackTrace();
            System.exit(1);
        }
    }
}
