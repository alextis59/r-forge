import forge.ai.AITest;
import forge.deck.CardPool;
import forge.deck.DeckFormat;
import forge.deck.generation.DeckGenPool;
import forge.deck.generation.DeckGenerator2Color;
import forge.deck.generation.DeckGenerator3Color;
import forge.deck.generation.DeckGenerator5Color;
import forge.model.FModel;
import forge.util.MyRandom;
import org.testng.TestNG;

import java.util.Random;
import java.util.Set;
import java.util.TreeMap;

/** Load the catalog outside the original one-second test deadlines. */
public final class DeckGenerationReference extends AITest {
    private static void trace() {
        var db = FModel.getMagicDb().getCommonCards();
        var format = DeckFormat.Constructed;
        for (int slots : new int[]{2, 3, 5}) {
            MyRandom.setRandom(new Random(117));
            var generator = switch (slots) {
                case 2 -> new DeckGenerator2Color(db, format, "white", "blue");
                case 3 -> new DeckGenerator3Color(db, format, "white", "blue", "black");
                default -> new DeckGenerator5Color(db, format);
            };
            CardPool deck = generator.getDeck(60, false);
            System.out.printf("TRACE deck-generation|constructed|%d|%d%n", slots, deck.countAll());
        }

        var fixture = new DeckGenPool();
        var fixtureNames = Set.of("Wall of Omens", "Aven Fisher", "Air Elemental", "Raise the Alarm",
                "Concentrate", "Opportunity", "Llanowar Elves", "Sol Ring", "Tranquil Cove");
        fixture.addAll(db.getAllCards(card -> fixtureNames.contains(card.getName())));
        for (int size : new int[]{12, 16}) {
            MyRandom.setRandom(new Random(117));
            var generator = new DeckGenerator2Color(fixture, format, "white", "blue");
            generator.setUseArtifacts(false);
            var deck = generator.getDeck(size, false);
            var names = new TreeMap<String, Integer>();
            for (var entry : deck) names.merge(entry.getKey().getName(), entry.getValue(), Integer::sum);
            if (size == 12) {
                String cards = String.join(",", names.entrySet().stream()
                        .map(entry -> entry.getKey() + "=" + entry.getValue()).toList());
                System.out.printf("TRACE deck-generation|curve|%d|%s%n", deck.countAll(), cards);
                var printings = new TreeMap<String, String>();
                for (var entry : deck) {
                    var card = entry.getKey();
                    printings.put(card.getName(), card.getEdition() + "/" + card.getCollectorNumber());
                }
                System.out.printf("TRACE deck-generation|printings|%s%n", printings);
            } else {
                int lands = 0;
                for (var entry : deck) if (entry.getKey().getRules().getType().isLand()) lands += entry.getValue();
                System.out.printf("TRACE deck-generation|dual|%d|%d|%d|%b|%b%n", deck.countAll(), lands,
                        names.getOrDefault("Tranquil Cove", 0), names.containsKey("Llanowar Elves"), names.containsKey("Sol Ring"));
            }
        }

        var scarce = new DeckGenPool();
        for (String name : new String[]{"Wall of Omens", "Acolyte's Reward"}) scarce.add(db.getCard(name));
        for (boolean ai : new boolean[]{false, true}) {
            MyRandom.setRandom(new Random(117));
            var generator = new DeckGenerator2Color(scarce, format, "white", "blue");
            generator.setSingleton(true);
            var deck = generator.getDeck(12, ai);
            var names = new TreeMap<String, Integer>();
            for (var entry : deck) names.merge(entry.getKey().getName(), entry.getValue(), Integer::sum);
            System.out.printf("TRACE deck-generation|singleton|%b|%d|%d|%d|%d%n", ai, deck.countAll(),
                    names.getOrDefault("Plains", 0), names.getOrDefault("Acolyte's Reward", 0), names.getOrDefault("Wall of Omens", 0));
        }
    }

    public static void main(String[] args) {
        new DeckGenerationReference().initializeModel();
        MyRandom.setRandom(new Random(117));
        if (args.length > 0) {
            TestNG.main(args);
        } else {
            trace();
        }
    }
}
