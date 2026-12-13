package forge.ai;

import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.zone.ZoneType;
import java.util.List;
import java.util.stream.Collectors;

final class TronSearchTrace {
    static void run(CastingTrace t) {
        for (String mode : List.of("colorless", "colored-only", "land", "no-land", "missing-mine", "missing-plant", "missing-tower")) {
            var game = t.initAndCreateGame();
            var p = game.getPlayers().get(1);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
            t.addCards("Forest",2,p);
            var tron = List.of("Urza's Mine","Urza's Power Plant","Urza's Tower");
            if (mode.startsWith("missing-")) {
                String want = switch(mode) {case "missing-mine" -> tron.get(0); case "missing-plant" -> tron.get(1); default -> tron.get(2);};
                for (String land : tron) if (!land.equals(want)) t.addCard(land,p);
            }
            List<String> library = switch (mode) {
                case "colorless" -> List.of("Shock","Grizzly Bears","Wurmcoil Engine","Lightning Bolt","Cancel","Forest");
                case "colored-only" -> List.of("Shock","Grizzly Bears","Llanowar Elves","Lightning Bolt","Cancel","Mountain");
                case "land" -> List.of("Shock","Forest","Grizzly Bears");
                case "no-land" -> List.of("Shock","Grizzly Bears");
                default -> tron;
            };
            for (String name : library) t.addCardToZone(name,p,ZoneType.Library);
            String name = mode.startsWith("color") ? "Ancient Stirrings" : "Sylvan Scrying";
            if (!t.cast(t.addCardToZone(name,p,ZoneType.Hand),p,null)) throw new AssertionError(mode);
            t.finishStack(game);
            System.out.printf("TRACE tron-search-%s|%s|%s|%s%n",mode,
                p.getCardsIn(ZoneType.Hand).stream().map(Card::getName).sorted().collect(Collectors.joining(",")),
                p.getCardsIn(ZoneType.Library).stream().map(Card::getName).sorted().collect(Collectors.joining(",")),
                p.getCardsIn(ZoneType.Graveyard).getFirst().getName());
        }
    }
}
