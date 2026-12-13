package forge.ai;

import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

final class OozeTrace {
    private static SpellAbility pump(Card ooze, Card original) {
        for (SpellAbility sa : ooze.getSpellAbilities()) {
            if (sa.getApi() == ApiType.Pump
                    && sa.isActivatedAbility()
                    && sa.getOriginalAbility() != null
                    && sa.getOriginalAbility().getHostCard().getId() == original.getId()) {
                sa.setActivatingPlayer(ooze.getController());
                return sa;
            }
        }
        return null;
    }

    private static void trace(
            String mode, String step, Game g, Player p, Player q, List<Card> donors) {
        List<String> rows = new ArrayList<>();
        for (Player seat : List.of(p, q))
            for (Card c : seat.getCardsIn(ZoneType.Battlefield)) {
                if (!c.getName().equals("Necrotic Ooze")) continue;
                List<String> abilities = new ArrayList<>();
                for (Card donor : donors) {
                    SpellAbility sa = pump(c, donor);
                    if (sa == null) {
                        abilities.add("-");
                        continue;
                    }
                    int power = Integer.parseInt(sa.getParamOrDefault("NumAtt", "0"));
                    int toughness = Integer.parseInt(sa.getParamOrDefault("NumDef", "0"));
                    abilities.add(
                            power
                                    + "/"
                                    + toughness
                                    + "/"
                                    + sa.getActivationsThisTurn()
                                    + "/"
                                    + sa.canPlay());
                }
                rows.add(
                        (seat == p)
                                + "/"
                                + c.getNetPower()
                                + "/"
                                + c.getNetToughness()
                                + "/"
                                + String.join(",", abilities));
            }
        Collections.sort(rows);
        System.out.println(
                "TRACE ooze-"
                        + mode
                        + "-"
                        + step
                        + "|"
                        + g.getStack().size()
                        + "|"
                        + String.join(";", rows));
    }

    private static void activate(Card ooze, Card donor) {
        SpellAbility ability = pump(ooze, donor);
        if (ability == null
                || !((PlayerControllerAi) ooze.getController().getController())
                        .playWithRollback(ability, null)) throw new AssertionError(donor);
    }

    static void run(CastingTrace t) {
        for (String mode :
                List.of(
                        "one",
                        "opposing",
                        "two",
                        "different",
                        "exiled",
                        "reanimated",
                        "stifled",
                        "stolen",
                        "clone",
                        "next-turn")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1);
            q.setTeam(0);
            p.setLife(20, null);
            q.setLife(20, null);
            for (Player seat : List.of(p, q)) {
                t.addCards("Swamp", 4, seat);
                t.addCards("Bayou", 8, seat);
                t.addCards("Volcanic Island", 4, seat);
                for (int i = 0; i < 4; i++) t.addCardToZone("Island", seat, ZoneType.Library);
            }
            Player owner = mode.equals("opposing") ? q : p;
            List<Card> donors = new ArrayList<>();
            donors.add(t.addCardToZone("Basking Rootwalla", owner, ZoneType.Graveyard));
            if (mode.equals("two") || mode.equals("different"))
                donors.add(
                        t.addCardToZone(
                                mode.equals("two") ? "Basking Rootwalla" : "Blazing Rootwalla",
                                q,
                                ZoneType.Graveyard));
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
            t.finishSpyAction(g);
            Card oozeCard = t.addCardToZone("Necrotic Ooze", p, ZoneType.Hand);
            if (!t.cast(oozeCard, p, sa -> {})) throw new AssertionError(mode);
            t.finishStack(g);
            Card ooze = g.getCardState(oozeCard, null);
            trace(mode, "entered", g, p, q, donors);
            activate(ooze, donors.get(0));
            trace(mode, "activated", g, p, q, donors);
            if (mode.equals("exiled") || mode.equals("stifled")) {
                boolean done;
                if (mode.equals("stifled")) {
                    var top = g.getStack().peekAbility();
                    done =
                            t.cast(
                                    t.addCardToZone("Stifle", q, ZoneType.Hand),
                                    q,
                                    sa -> sa.getTargets().add(top));
                } else
                    done =
                            t.cast(
                                    t.addCardToZone("Cremate", q, ZoneType.Hand),
                                    q,
                                    sa -> sa.getTargets().add(donors.get(0)));
                if (!done) throw new AssertionError(mode);
                g.getStack().resolveStack();
                t.finishSpyAction(g);
                trace(mode, "response", g, p, q, donors);
            }
            t.finishStack(g);
            trace(mode, "resolved", g, p, q, donors);
            if (donors.size() == 2) {
                activate(ooze, donors.get(1));
                t.finishStack(g);
                trace(mode, "second", g, p, q, donors);
            }
            if (mode.equals("stolen")) {
                t.addCard("Vedalken Orrery", q);
                t.finishSpyAction(g);
                if (!t.cast(
                        t.addCardToZone("Act of Treason", q, ZoneType.Hand),
                        q,
                        sa -> sa.getTargets().add(ooze))) throw new AssertionError(mode);
                t.finishStack(g);
                trace(mode, "changed", g, p, q, donors);
            }
            if (mode.equals("clone")) {
                if (!t.cast(t.addCardToZone("Clone", p, ZoneType.Hand), p, sa -> {}))
                    throw new AssertionError(mode);
                t.finishStack(g);
                trace(mode, "copied", g, p, q, donors);
            }
            if (mode.equals("next-turn")) {
                g.getPhaseHandler().devModeSet(PhaseType.END_OF_TURN, p);
                if (!g.getPhaseHandler()
                        .devAdvanceThroughTurnEnd(PhaseType.MAIN1, () -> t.finishStack(g)))
                    throw new AssertionError(mode);
                t.finishSpyAction(g);
                trace(mode, "next", g, p, q, donors);
            }
            if (mode.equals("reanimated")) {
                if (!t.cast(
                        t.addCardToZone("Reanimate", p, ZoneType.Hand),
                        p,
                        sa -> sa.getTargets().add(donors.get(0)))) throw new AssertionError(mode);
                t.finishStack(g);
                trace(mode, "left", g, p, q, donors);
                Card root = g.getCardState(donors.get(0), null);
                if (!t.cast(
                        t.addCardToZone("Murder", p, ZoneType.Hand),
                        p,
                        sa -> sa.getTargets().add(root))) throw new AssertionError(mode);
                t.finishStack(g);
                donors.set(0, g.getCardState(root, null));
                trace(mode, "returned", g, p, q, donors);
            }
        }
    }
}
