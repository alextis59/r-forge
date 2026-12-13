package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.keyword.Keyword;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

final class ControlTrace {
    private static String board(Player p) {
        List<String> rows = new ArrayList<>();
        for (Card c : p.getCardsIn(ZoneType.Battlefield)) {
            if (c.isPhasedOut()) continue;
            if (c.getName().equals("Grizzly Bears"))
                rows.add(
                        "bear/"
                                + c.getNetPower()
                                + "/"
                                + c.getNetToughness()
                                + "/"
                                + c.hasKeyword(Keyword.HASTE)
                                + "/"
                                + c.hasKeyword(Keyword.TRAMPLE));
            else if (c.isAura()) rows.add(c.getName() + "/" + c.getAttachedTo().getName());
            else if (c.isBasicLand()) rows.add(c.getName() + "/" + c.isTapped());
        }
        Collections.sort(rows);
        return String.join(",", rows);
    }

    private static String deadBear(Player p) {
        for (ZoneType z : List.of(ZoneType.Exile, ZoneType.Hand, ZoneType.Graveyard)) {
            if (p.getCardsIn(z).stream().anyMatch(c -> c.getName().equals("Grizzly Bears")))
                return z.toString();
        }
        return "-";
    }

    private static void trace(String mode, String step, Game g, Player p, Player q) {
        System.out.println(
                "TRACE layers-"
                        + mode
                        + "-"
                        + step
                        + "|"
                        + board(p)
                        + "|"
                        + board(q)
                        + "|"
                        + deadBear(p)
                        + "|"
                        + deadBear(q)
                        + "|"
                        + g.getStack().size());
    }

    private static void cast(CastingTrace t, String spell, Player actor, Card target) {
        if (!t.cast(
                t.addCardToZone(spell, actor, ZoneType.Hand),
                actor,
                sa -> sa.getTargets().add(target))) throw new AssertionError(spell);
    }

    private static Card find(Player p, String name) {
        return p.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.getName().equals(name))
                .findFirst()
                .orElseThrow();
    }

    private static void damage(CastingTrace t) {
        for (String mode : List.of("player", "bounced", "hexproof", "hexproof-bounced")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1);
            q.setTeam(0);
            p.setLife(20, null);
            q.setLife(20, null);
            Card mage = t.addCard("Prodigal Pyromancer", q);
            mage.setSickness(false);
            Card beast = t.addCard("Primal Huntbeast", q);
            t.addCard("Lifelink", q).attachToEntity(mage, null);
            t.addCard("Vedalken Orrery", p);
            t.addCards("Mountain", 3, p);
            t.addCard("Island", q);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
            t.finishSpyAction(g);
            var ping =
                    mage.getSpellAbilities().stream()
                            .filter(sa -> sa.isActivatedAbility())
                            .findFirst()
                            .orElseThrow()
                            .copy();
            ping.setActivatingPlayer(q);
            if (!((PlayerControllerAi) q.getController())
                    .playWithRollback(
                            ping,
                            sa -> sa.getTargets().add(mode.startsWith("hexproof") ? beast : p)))
                throw new AssertionError(mode);
            cast(t, "Act of Treason", p, mage);
            g.getStack().resolveStack();
            t.finishSpyAction(g);
            if (mode.endsWith("bounced")) cast(t, "Unsummon", q, mage);
            t.finishStack(g);
            System.out.println(
                    "TRACE layers-ping-"
                            + mode
                            + "|"
                            + p.getLife()
                            + "|"
                            + q.getLife()
                            + "|"
                            + beast.getDamage()
                            + "|"
                            + g.getStack().size());
        }
    }

    private static void linked(CastingTrace t) {
        for (boolean before : List.of(false, true)) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1);
            q.setTeam(0);
            p.setLife(20, null);
            q.setLife(20, null);
            t.addCards("Swamp", 3, p);
            t.addCards("Plains", 2, p);
            t.addCards("Island", 6, q);
            t.addCard("Vedalken Orrery", q);
            Card bear = t.addCard("Grizzly Bears", q);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
            t.finishSpyAction(g);
            if (!t.cast(t.addCardToZone("Oubliette", p, ZoneType.Hand), p, null))
                throw new AssertionError();
            g.getStack().resolveStack();
            t.finishSpyAction(g);
            Card prison = find(p, "Oubliette");
            if (!before) t.finishStack(g);
            cast(t, "Confiscate", q, prison);
            t.finishStack(g);
            if (!bear.isPhasedOut()) throw new AssertionError("prison did not phase its target");
            trace("prison-" + before, "taken", g, p, q);
            cast(t, "Disenchant", p, prison);
            t.finishStack(g);
            if (bear.isPhasedOut() || !bear.isTapped())
                throw new AssertionError("prison did not release its target tapped");
            trace("prison-" + before, "released", g, p, q);
        }
    }

    static void run(CastingTrace t) {
        damage(t);
        linked(t);
        for (String mode :
                List.of(
                        "cleanup",
                        "threaten",
                        "mutiny",
                        "trample",
                        "instinct",
                        "path",
                        "response",
                        "bounce",
                        "fizzle",
                        "aura-falls",
                        "aura-stolen",
                        "inner-destroyed",
                        "outer-destroyed",
                        "temporary-over-aura",
                        "own-target",
                        "phase-aura",
                        "phase-bear")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1);
            q.setTeam(0);
            p.setLife(20, null);
            q.setLife(20, null);
            for (Player actor : List.of(p, q)) {
                t.addCards("Tundra", 6, actor);
                t.addCards("Plateau", 4, actor);
                t.addCard("Vedalken Orrery", actor);
            }
            t.addCardToZone("Forest", p, ZoneType.Library);
            t.addCardToZone("Island", q, ZoneType.Library);
            Card bear = t.addCard("Grizzly Bears", mode.equals("own-target") ? p : q);
            bear.setTapped(true);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
            t.finishSpyAction(g);
            String first =
                    switch (mode) {
                        case "aura-falls",
                                        "aura-stolen",
                                        "outer-destroyed",
                                        "inner-destroyed",
                                        "temporary-over-aura",
                                        "phase-aura",
                                        "phase-bear" ->
                                "Mind Control";
                        case "response", "fizzle" -> "Path to Exile";
                        case "mutiny" -> "Mark of Mutiny";
                        case "trample" -> "Traitorous Blood";
                        case "instinct" -> "Traitorous Instinct";
                        case "threaten" -> "Threaten";
                        default -> "Act of Treason";
                    };
            cast(t, first, p, bear);
            if (mode.equals("response")) cast(t, "Act of Treason", p, bear);
            if (mode.equals("fizzle")) cast(t, "Unsummon", q, bear);
            g.getStack().resolveStack();
            t.finishSpyAction(g);
            trace(mode, "first", g, p, q);
            switch (mode) {
                case "path" -> cast(t, "Path to Exile", p, bear);
                case "bounce" -> cast(t, "Unsummon", q, bear);
                case "aura-falls" -> cast(t, "Disenchant", q, find(p, "Mind Control"));
                case "aura-stolen", "outer-destroyed", "inner-destroyed" ->
                        cast(t, "Confiscate", q, find(p, "Mind Control"));
                case "temporary-over-aura" -> cast(t, "Act of Treason", q, bear);
                case "phase-aura" -> cast(t, "Clever Concealment", p, find(p, "Mind Control"));
                case "phase-bear" -> cast(t, "Reality Ripple", q, bear);
            }
            t.finishStack(g);
            trace(mode, "second", g, p, q);
            if (mode.equals("outer-destroyed")) cast(t, "Disenchant", p, find(q, "Confiscate"));
            if (mode.equals("inner-destroyed")) cast(t, "Disenchant", p, find(q, "Mind Control"));
            t.finishStack(g);
            trace(mode, "third", g, p, q);
            if (!g.getPhaseHandler().devAdvanceToPhase(PhaseType.CLEANUP, () -> t.finishStack(g)))
                throw new AssertionError(mode + " cleanup");
            t.finishSpyAction(g);
            trace(mode, "cleanup", g, p, q);
            if (mode.equals("phase-aura") || mode.equals("phase-bear")) {
                forge.game.phase.Untap.doPhasing(p);
                t.finishSpyAction(g);
                trace(mode, "phased-in", g, p, q);
            }
        }
    }
}
