package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;

import java.util.List;

final class PerpetualTrace {
    private static String cards(Player p, ZoneType zone) {
        return String.join(
                ",",
                p.getCardsIn(zone).stream()
                        .filter(c -> !c.getName().equals("Island"))
                        .map(
                                c ->
                                        c.getName()
                                                + "/"
                                                + c.getPerpetual().size()
                                                + (zone == ZoneType.Battlefield
                                                        ? (c.isTapped() ? "/T" : "/U")
                                                        : ""))
                        .sorted()
                        .toList());
    }

    private static void state(String mode, String step, Game g, Player p) {
        System.out.printf(
                "TRACE perpetual-%s-%s|%d|%s|%s%n",
                mode,
                step,
                g.getStack().size(),
                cards(p, ZoneType.Hand),
                cards(p, ZoneType.Battlefield));
    }

    static void run(CastingTrace trace) {
        for (String mode :
                List.of(
                        "mixed",
                        "creatures",
                        "basic",
                        "nonbasic",
                        "empty",
                        "stifle",
                        "source-left",
                        "departed",
                        "twice",
                        "clone",
                        "marked-clone")) {
            Game game = trace.initAndCreateGame();
            Player caster = game.getPlayers().get(1), other = game.getPlayers().get(0);
            caster.setTeam(1);
            other.setTeam(0);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, caster);
            trace.addCards("Plains", 4, caster);
            trace.addCards("Island", 5, other);
            List<String> hand =
                    switch (mode) {
                        case "departed" -> List.of("Forest", "Wind Strider");
                        case "creatures" -> List.of("Raging Goblin", "Hill Giant");
                        case "basic" -> List.of("Swamp", "Swamp", "Forest");
                        case "nonbasic" -> List.of("Forest", "Wasteland");
                        case "empty" -> List.of();
                        case "marked-clone" -> List.of("Clone");
                        default -> List.of("Forest", "Runeclaw Bear");
                    };
            for (String name : hand) trace.addCardToZone(name, other, ZoneType.Hand);
            trace.addCardToZone("Shock", other, ZoneType.Hand);
            if (!trace.cast(
                    trace.addCardToZone("Boareskyr Tollkeeper", caster, ZoneType.Hand),
                    caster,
                    null)) {
                throw new AssertionError(mode);
            }
            game.getStack().resolveStack();
            trace.finishSpyAction(game);
            state(mode, "entry", game, other);
            if (mode.equals("stifle")) {
                var trigger = game.getStack().peekAbility();
                if (!trace.cast(
                        trace.addCardToZone("Stifle", other, ZoneType.Hand),
                        other,
                        a -> a.getTargets().add(trigger))) {
                    throw new AssertionError("Stifle");
                }
            } else if (mode.equals("source-left")
                    || mode.equals("clone")
                    || mode.equals("marked-clone")) {
                Card source = caster.getCreaturesInPlay().getFirst();
                game.getAction().moveTo(ZoneType.Hand, source, null, null);
                if (mode.equals("marked-clone")) trace.addCard("Runeclaw Bear", other);
            } else if (mode.equals("departed")) {
                Card flash =
                        other.getCardsIn(ZoneType.Hand).stream()
                                .filter(c -> c.getName().equals("Wind Strider"))
                                .findFirst()
                                .orElseThrow();
                if (!trace.cast(flash, other, null)) throw new AssertionError("flash response");
            }
            trace.finishStack(game);
            state(mode, "choice", game, other);
            if (mode.equals("twice")) {
                if (!trace.cast(
                        trace.addCardToZone("Boareskyr Tollkeeper", caster, ZoneType.Hand),
                        caster,
                        null)) {
                    throw new AssertionError("second source");
                }
                trace.finishStack(game);
                state(mode, "second", game, other);
            }
            Card selected =
                    other.getCardsIn(ZoneType.Hand).stream()
                            .filter(Card::hasPerpetual)
                            .findFirst()
                            .orElse(null);
            if (selected == null) continue;
            Card entered = game.getAction().moveTo(ZoneType.Battlefield, selected, null, null);
            trace.finishSpyAction(game);
            state(mode, "battlefield", game, other);
            if (mode.equals("clone")) {
                Card clone = trace.addCardToZone("Clone", other, ZoneType.Hand);
                game.getPhaseHandler().devModeSet(PhaseType.MAIN1, other);
                if (!trace.cast(clone, other, null)) throw new AssertionError("casting Clone");
                trace.finishStack(game);
                state(mode, "copied", game, other);
            }
            Card bounced = game.getAction().moveTo(ZoneType.Hand, entered, null, null);
            state(mode, "bounced", game, other);
            game.getAction().moveTo(ZoneType.Battlefield, bounced, null, null);
            trace.finishSpyAction(game);
            state(mode, "returned", game, other);
        }
    }
}
