package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.keyword.Keyword;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

final class AmassTrace {
    private static void trace(String mode, String step, Game game, Player p) {
        List<String> armies = new ArrayList<>();
        int counters = 0;
        for (Card c : p.getCardsIn(ZoneType.Battlefield)) {
            if (c.getName().equals("Woodland Champion"))
                counters = c.getCounters(CounterEnumType.P1P1);
            if (c.getType().hasCreatureType("Army"))
                armies.add(
                        c.getName()
                                + "/"
                                + c.getCounters(CounterEnumType.P1P1)
                                + "/"
                                + c.getType().hasCreatureType("Zombie")
                                + "/"
                                + c.getType().hasCreatureType("Orc")
                                + "/"
                                + c.hasKeyword(Keyword.FLYING)
                                + "/"
                                + c.hasKeyword(Keyword.DEATHTOUCH)
                                + "/"
                                + c.hasKeyword(Keyword.HEXPROOF)
                                + "/"
                                + c.hasKeyword(Keyword.MENACE)
                                + "/"
                                + c.isToken());
        }
        Collections.sort(armies);
        long effects =
                p.getCardsIn(ZoneType.Command).stream()
                        .filter(c -> c.getName().equals("Amass Effect"))
                        .count();
        System.out.println(
                "TRACE amass-"
                        + mode
                        + "-"
                        + step
                        + "|"
                        + game.getStack().size()
                        + "|"
                        + p.getLife()
                        + "|"
                        + p.getCreaturesInPlay().size()
                        + "|"
                        + counters
                        + "|"
                        + String.join(",", armies)
                        + "|"
                        + effects);
    }

    static void run(CastingTrace t) {
        for (String mode :
                List.of(
                        "skylord",
                        "doubled",
                        "procession",
                        "solemnity",
                        "pan",
                        "hushed",
                        "direct-hushed",
                        "repeat",
                        "mixed",
                        "changeling",
                        "keywords",
                        "orc-first")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1);
            q.setTeam(0);
            p.setLife(20, null);
            q.setLife(20, null);
            t.addCard("Woodland Champion", p);
            t.addCards("Island", 8, p);
            t.addCards("Swamp", 8, p);
            for (int i = 0; i < 3; i++) t.addCardToZone("Forest", p, ZoneType.Library);
            String modifier =
                    switch (mode) {
                        case "doubled" -> "Doubling Season";
                        case "procession" -> "Anointed Procession";
                        case "solemnity" -> "Solemnity";
                        case "pan" -> "Panharmonicon";
                        case "hushed", "direct-hushed" -> "Hushbringer";
                        case "changeling" -> "Changeling Outcast";
                        default -> null;
                    };
            if (modifier != null) t.addCard(modifier, p);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
            t.finishSpyAction(g);
            List<String> spells =
                    switch (mode) {
                        case "direct-hushed" -> List.of("Relentless Advance");
                        case "repeat" -> List.of("Eternal Skylord", "Relentless Advance");
                        case "mixed" -> List.of("Eternal Skylord", "Mordor Muster");
                        case "keywords" ->
                                List.of(
                                        "Gleaming Overseer",
                                        "Vizier of the Scorpion",
                                        "Eternal Skylord");
                        case "orc-first" -> List.of("Mordor Muster", "Eternal Skylord");
                        default -> List.of("Eternal Skylord");
                    };
            for (int i = 0; i < spells.size(); i++) {
                String spell = spells.get(i);
                if (!t.cast(t.addCardToZone(spell, p, ZoneType.Hand), p, sa -> {}))
                    throw new AssertionError(spell);
                int action = 0;
                while (!g.getStack().isEmpty()) {
                    g.getStack().resolveStack();
                    t.finishSpyAction(g);
                    trace(mode, i + "-" + action++, g, p);
                }
            }
        }
    }
}
