package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.keyword.Keyword;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;

import java.util.List;

final class DeathCopyTrace {
    private static void state(String mode, String step, Game game, Player p) {
        var tokens =
                p.getCardsIn(ZoneType.Battlefield).stream()
                        .filter(Card::isToken)
                        .map(
                                c ->
                                        c.getName()
                                                + "/"
                                                + c.getNetPower()
                                                + "/"
                                                + c.getNetToughness()
                                                + "/"
                                                + c.getColor().getColor()
                                                + "/"
                                                + c.getType().isLegendary()
                                                + "/"
                                                + c.getType().hasSubtype("Zombie")
                                                + "/"
                                                + c.getType().hasSubtype("God")
                                                + "/"
                                                + c.isTransformable()
                                                + "/"
                                                + c.isTransformed()
                                                + "/"
                                                + c.isBackSide()
                                                + "/"
                                                + c.hasKeyword(Keyword.VIGILANCE))
                        .sorted()
                        .toList();
        System.out.printf(
                "TRACE death-copy-%s-%s|%d|%s%n",
                mode, step, game.getStack().size(), String.join(";", tokens));
    }

    private static void heliod(CastingTrace t) {
        for (String mode :
                List.of(
                        "own", "one", "two", "three", "left", "entered", "flash", "front",
                        "no-red")) {
            Game game = t.initAndCreateGame();
            Player p = game.getPlayers().get(1), other = game.getPlayers().get(0);
            p.setTeam(1);
            other.setTeam(0);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
            t.addCard("Plains", p);
            t.addCard(mode.equals("no-red") ? "Plains" : "Mountain", p);
            Card source = t.addCard("Heliod, the Radiant Dawn", p);
            if (!mode.equals("entered") && !mode.equals("front"))
                source.changeCardState("Transform", null, null);
            t.finishSpyAction(game);
            Player draws = mode.equals("own") ? p : other;
            for (int i = 0; i < 5; i++) t.addCardToZone("Plains", draws, ZoneType.Library);
            draws.drawCards(
                    mode.equals("one") ? 1 : mode.equals("three") || mode.equals("no-red") ? 3 : 2);
            if (mode.equals("entered")) source.changeCardState("Transform", null, null);
            if (mode.equals("left")) game.getAction().moveTo(ZoneType.Hand, source, null, null);
            if (mode.equals("flash") || mode.equals("front"))
                game.getPhaseHandler().devModeSet(PhaseType.MAIN2, other);
            t.finishSpyAction(game);
            Card giant = t.addCardToZone("Hill Giant", p, ZoneType.Hand);
            var sa = giant.getFirstSpellAbility();
            sa.setActivatingPlayer(p);
            boolean cast =
                    sa.canPlay()
                            && ComputerUtilCost.canPayCost(sa, p, false)
                            && t.cast(giant, p, null);
            System.out.printf("TRACE heliod-cost-%s|%b|%d%n", mode, cast, game.getStack().size());
        }
        for (String mode : List.of("none", "return", "left")) {
            Game game = t.initAndCreateGame();
            Player p = game.getPlayers().get(1);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
            t.addCards("Plains", 4, p);
            t.addCardToZone("Heliod, the Radiant Dawn", p, ZoneType.Graveyard);
            t.addCardToZone("Runeclaw Bear", p, ZoneType.Graveyard);
            Card enchantment =
                    mode.equals("none") ? null : t.addCardToZone("Rancor", p, ZoneType.Graveyard);
            if (!t.cast(t.addCardToZone("Heliod, the Radiant Dawn", p, ZoneType.Hand), p, null))
                throw new AssertionError(mode);
            game.getStack().resolveStack();
            t.finishSpyAction(game);
            System.out.printf("TRACE heliod-return-%s-entry|%d%n", mode, game.getStack().size());
            if (mode.equals("left"))
                game.getAction().moveTo(ZoneType.Exile, enchantment, null, null);
            t.finishStack(game);
            var names = p.getCardsIn(ZoneType.Hand).stream().map(Card::getName).sorted().toList();
            System.out.printf("TRACE heliod-return-%s-result|%s%n", mode, String.join(";", names));
        }
    }

    static void run(CastingTrace t) {
        heliod(t);
        for (String mode :
                List.of(
                        "front",
                        "back",
                        "both-die",
                        "opponent",
                        "exile",
                        "source-left",
                        "yard-left",
                        "stifled",
                        "doubled")) {
            Game game = t.initAndCreateGame();
            Player p = game.getPlayers().get(1), other = game.getPlayers().get(0);
            p.setTeam(1);
            other.setTeam(0);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
            t.addCards("Island", 4, p);
            t.addCards("Swamp", 4, p);
            t.addCard("Island", other);
            Card source = t.addCard("Ratadrabik of Urborg", p);
            Card heliod =
                    t.addCard("Heliod, the Radiant Dawn", mode.equals("opponent") ? other : p);
            if (mode.equals("doubled")) t.addCard("Anointed Procession", p);
            t.finishSpyAction(game);
            if (mode.equals("back")) {
                var sa =
                        heliod.getSpellAbilities().stream()
                                .filter(a -> a.getApi() == forge.game.ability.ApiType.SetState)
                                .findFirst()
                                .orElseThrow();
                sa.setActivatingPlayer(p);
                if (!((PlayerControllerAi) p.getController()).playWithRollback(sa, null))
                    throw new AssertionError(mode);
                t.finishStack(game);
            }
            if (mode.equals("exile")) {
                game.getAction().moveTo(ZoneType.Exile, heliod, null, null);
            } else {
                boolean sweep = mode.equals("both-die");
                Card spell = t.addCardToZone(sweep ? "Damnation" : "Murder", p, ZoneType.Hand);
                if (!t.cast(spell, p, sweep ? null : a -> a.getTargets().add(heliod)))
                    throw new AssertionError(mode);
                game.getStack().resolveStack();
            }
            t.finishSpyAction(game);
            state(mode, "death", game, p);
            if (mode.equals("source-left"))
                game.getAction().moveTo(ZoneType.Hand, source, null, null);
            if (mode.equals("yard-left")) {
                var dead =
                        p.getCardsIn(ZoneType.Graveyard).stream()
                                .filter(c -> c.getName().startsWith("Heliod,"))
                                .findFirst()
                                .orElseThrow();
                game.getAction().moveTo(ZoneType.Exile, dead, null, null);
            }
            if (mode.equals("stifled")) {
                var trigger = game.getStack().peekAbility();
                if (!t.cast(
                        t.addCardToZone("Stifle", other, ZoneType.Hand),
                        other,
                        a -> a.getTargets().add(trigger))) throw new AssertionError(mode);
            }
            t.finishStack(game);
            state(mode, "resolved", game, p);
            if (mode.equals("front") || mode.equals("back")) {
                var token =
                        p.getCardsIn(ZoneType.Battlefield).stream()
                                .filter(Card::isToken)
                                .findFirst()
                                .orElseThrow();
                if (!token.changeCardState("Transform", null, null)) throw new AssertionError(mode);
                t.finishSpyAction(game);
                state(mode, "changed", game, p);
            }
        }
    }
}
