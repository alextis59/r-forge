package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.keyword.Keyword;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;

import java.util.List;
import java.util.stream.Collectors;

final class DashTrace {
    private static void trace(String mode, String step, Game g, Player p) {
        String bodies =
                p.getCreaturesInPlay().stream()
                        .map(
                                c ->
                                        c.getName()
                                                + "/"
                                                + c.getNetPower()
                                                + "/"
                                                + c.getNetToughness()
                                                + "/"
                                                + c.hasKeyword(Keyword.HASTE)
                                                + "/"
                                                + c.hasSVar("EndOfTurnLeavePlay")
                                                + "/"
                                                + ComputerUtilCard.evaluateCreature(c))
                        .sorted()
                        .collect(Collectors.joining(","));
        String hand =
                p.getCardsIn(ZoneType.Hand).stream()
                        .map(Card::getName)
                        .sorted()
                        .collect(Collectors.joining(","));
        String grave =
                p.getCardsIn(ZoneType.Graveyard).stream()
                        .map(Card::getName)
                        .sorted()
                        .collect(Collectors.joining(","));
        long tapped = p.getLandsInPlay().stream().filter(Card::isTapped).count();
        System.out.println(
                "TRACE dash-"
                        + mode
                        + "-"
                        + step
                        + "|"
                        + tapped
                        + "|"
                        + bodies
                        + "|"
                        + hand
                        + "|"
                        + grave
                        + "|"
                        + g.getStack().size());
    }

    static void run(CastingTrace t) {
        for (String mode :
                List.of(
                        "regular",
                        "dash",
                        "riot",
                        "bounce-recast",
                        "counter-trigger",
                        "counter-spell",
                        "reduced",
                        "two-reducers",
                        "scout",
                        "blocked",
                        "main-two")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1);
            q.setTeam(0);
            p.setLife(20, null);
            q.setLife(mode.equals("riot") ? 2 : 20, null);
            t.fillLibrary(p, 6);
            t.fillLibrary(q, 6);
            boolean scout = List.of("scout", "blocked", "main-two").contains(mode);
            boolean discount = mode.equals("reduced") || mode.equals("two-reducers");
            String name =
                    scout || mode.equals("riot")
                            ? "Mardu Scout"
                            : discount ? "Sprinting Warbrute" : "Lightning Berserker";
            if (mode.equals("riot")) t.addCard("Rhythm of the Wild", p);
            if (discount) t.addCard("Warbringer", p);
            if (mode.equals("two-reducers")) t.addCard("Warbringer", p);
            if (mode.equals("blocked")) t.addCard("Craw Wurm", q);
            t.addCard("Mountain", p);
            if (!mode.equals("two-reducers"))
                t.addCard(scout || discount ? "Plains" : "Mountain", p);
            t.addCards("Island", 2, q);
            Card host = t.addCardToZone(name, p, ZoneType.Hand);
            g.getPhaseHandler()
                    .devModeSet(mode.equals("main-two") ? PhaseType.MAIN2 : PhaseType.MAIN1, p);
            t.finishSpyAction(g);
            SpellAbility dash =
                    host.getSpellAbilities().stream()
                            .filter(SpellAbility::isDash)
                            .findFirst()
                            .orElseThrow()
                            .copy();
            dash.setActivatingPlayer(p);
            if (scout || mode.equals("dash")) {
                boolean preferred =
                        ((PlayerControllerAi) p.getController()).getAi().canPlaySa(dash)
                                == AiPlayDecision.WillPlay;
                System.out.println("TRACE dash-" + mode + "-preferred|" + preferred);
            }
            boolean paid =
                    mode.equals("regular")
                            ? t.cast(host, p, null)
                            : ((PlayerControllerAi) p.getController()).playWithRollback(dash, null);
            if (!paid) throw new AssertionError(mode);
            System.out.println(
                    "TRACE dash-"
                            + mode
                            + "-mana-value|"
                            + g.getStack().peekAbility().getHostCard().getCMC());
            trace(mode, "cast", g, p);
            if (mode.equals("counter-spell")) {
                SpellAbility target = g.getStack().peekAbility();
                if (!t.cast(
                        t.addCardToZone("Counterspell", q, ZoneType.Hand),
                        q,
                        sa -> sa.getTargets().add(target))) throw new AssertionError(mode);
            }
            t.finishStack(g);
            trace(mode, "resolved", g, p);
            if (mode.equals("dash")) {
                Card b = p.getCreaturesInPlay().getFirst();
                SpellAbility pump =
                        b.getSpellAbilities().stream()
                                .filter(SpellAbility::isActivatedAbility)
                                .findFirst()
                                .orElseThrow()
                                .copy();
                pump.setActivatingPlayer(p);
                if (!((PlayerControllerAi) p.getController()).playWithRollback(pump, null))
                    throw new AssertionError(mode);
                t.finishStack(g);
                trace(mode, "pumped", g, p);
            }
            if (mode.equals("bounce-recast")) {
                Card b = p.getCreaturesInPlay().getFirst();
                if (!t.cast(
                        t.addCardToZone("Unsummon", q, ZoneType.Hand),
                        q,
                        sa -> sa.getTargets().add(b))) throw new AssertionError(mode);
                t.finishStack(g);
                if (!t.cast(p.getCardsIn(ZoneType.Hand).getFirst(), p, null))
                    throw new AssertionError(mode);
                t.finishStack(g);
            }
            g.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
            if (!g.getPhaseHandler()
                    .devAdvanceToPhase(PhaseType.END_OF_TURN, () -> t.finishStack(g)))
                throw new AssertionError(mode);
            t.finishSpyAction(g);
            trace(mode, "end", g, p);
            if (mode.equals("counter-trigger")) {
                SpellAbility target = g.getStack().peekAbility();
                if (!t.cast(
                        t.addCardToZone("Stifle", q, ZoneType.Hand),
                        q,
                        sa -> sa.getTargets().add(target))) throw new AssertionError(mode);
            }
            t.finishStack(g);
            trace(mode, "done", g, p);
        }
    }
}
