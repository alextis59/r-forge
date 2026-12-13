package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;
import java.util.stream.Collectors;

final class SoulfireTrace {
    private static String cards(Player p, ZoneType z) {
        return p.getCardsIn(z).stream().filter(c -> !c.isImmutable()).map(Card::getName)
                .sorted().collect(Collectors.joining(","));
    }

    private static void trace(String mode, String step, Game game, Player p, Player q) {
        String effects = p.getCardsIn(ZoneType.Command).stream().map(Card::getName)
                .filter(name -> name.startsWith("Soulfire Grand Master"))
                .map(name -> name.replaceAll("\\([0-9]+\\)", "(#)")).sorted().collect(Collectors.joining(","));
        System.out.println("TRACE soulfire-" + mode + "-" + step + "|" + p.getLife() + "|" + q.getLife()
                + "|" + cards(p, ZoneType.Hand) + "|" + cards(p, ZoneType.Graveyard) + "|" + cards(q, ZoneType.Hand)
                + "|" + cards(q, ZoneType.Graveyard) + "|" + cards(p, ZoneType.Exile) + "|" + effects + "|" + game.getStack().size());
    }

    static void run(CastingTrace t) {
        for (String mode : List.of("resolve", "stifle", "counter", "fizzle", "source-leaves", "twice", "flashback", "opponent", "expires")) {
            Game game = t.initAndCreateGame();
            Player p = game.getPlayers().get(mode.equals("opponent") ? 0 : 1);
            Player q = game.getPlayers().get(mode.equals("opponent") ? 1 : 0);
            p.setTeam(1); q.setTeam(0); p.setLife(20, null); q.setLife(20, null);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, mode.equals("opponent") ? q : p);
            Card master = t.addCard("Soulfire Grand Master", p);
            Card bear = t.addCard("Runeclaw Bear", q);
            t.addCards("Mountain", 10, p);
            t.addCards("Island", 2, q);
            Card shock = t.addCardToZone("Shock", p, ZoneType.Hand);
            Card bolt = t.addCardToZone("Lightning Bolt", p, ZoneType.Hand);
            String answer = switch (mode) {
                case "counter" -> "Counterspell";
                case "fizzle", "source-leaves" -> "Unsummon";
                case "stifle" -> "Stifle";
                default -> null;
            };
            Card response = answer == null ? null : t.addCardToZone(answer, q, ZoneType.Hand);
            Card geist = mode.equals("flashback") ? t.addCardToZone("Geistflame", p, ZoneType.Graveyard) : null;
            for (int n = 0; n < (mode.equals("twice") ? 2 : 1); n++) {
                SpellAbility sa = master.getSpellAbilities().stream().filter(SpellAbility::isActivatedAbility).findFirst().orElseThrow().copy();
                sa.setActivatingPlayer(p);
                if (!((PlayerControllerAi)p.getController()).playWithRollback(sa, null)) throw new AssertionError(mode);
            }
            if (mode.equals("stifle")) {
                SpellAbility top = game.getStack().peekAbility();
                if (!t.cast(response, q, sa -> sa.getTargets().add(top))) throw new AssertionError(answer);
            }
            t.finishStack(game);
            trace(mode, "activated", game, p, q);
            if (mode.equals("expires")) {
                game.getEndOfTurn().executeUntil();
                game.getCleanup().executeUntil();
                game.getPhaseHandler().devModeSet(PhaseType.UPKEEP, q, 4);
                t.finishSpyAction(game);
                trace(mode, "next-turn", game, p, q);
            }
            if (geist != null) {
                var flash = geist.getAllPossibleAbilities(p, false).stream().filter(sa -> {
                    sa.setActivatingPlayer(p);
                    return sa.isSpell() && sa.canPlay();
                }).findFirst().orElseThrow();
                if (!((PlayerControllerAi)p.getController()).playWithRollback(flash, sa -> sa.getTargets().add(q))) throw new AssertionError(mode);
                t.finishStack(game);
                trace(mode, "graveyard-cast", game, p, q);
            }
            if (!t.cast(shock, p, sa -> {
                if (mode.equals("fizzle")) sa.getTargets().add(bear); else sa.getTargets().add(q);
            })) throw new AssertionError("Shock");
            t.finishSpyAction(game);
            trace(mode, "cast", game, p, q);
            if (mode.equals("counter")) {
                SpellAbility top = game.getStack().peekAbility();
                if (!t.cast(response, q, sa -> sa.getTargets().add(top))) throw new AssertionError(answer);
            } else if (mode.equals("fizzle") || mode.equals("source-leaves")) {
                if (!t.cast(response, q, sa -> sa.getTargets().add(mode.equals("fizzle") ? bear : master))) throw new AssertionError(answer);
            }
            t.finishStack(game);
            trace(mode, "resolved", game, p, q);
            if (!t.cast(bolt, p, sa -> sa.getTargets().add(q))) throw new AssertionError("Lightning Bolt");
            t.finishStack(game);
            trace(mode, "second", game, p, q);
            if (List.of("counter", "fizzle", "twice").contains(mode)) {
                game.getEndOfTurn().executeUntil();
                game.getCleanup().executeUntil();
                t.finishSpyAction(game);
                trace(mode, "cleanup", game, p, q);
            }
        }
    }
}
