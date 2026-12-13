package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.List;

final class WarpTrace {
    private static void trace(String mode, String step, Game g, Player owner) {
        var creatures = owner.getCreaturesInPlay().stream().map(Card::getName).sorted().toList();
        var hand = owner.getCardsIn(ZoneType.Hand).stream().map(Card::getName).sorted().toList();
        System.out.printf("TRACE warp-%s-%s|%d|%d|%s|%s|%d%n", mode, step,
                g.getStack().size(), owner.getLife(), String.join(",", creatures),
                String.join(",", hand), owner.getCardsIn(ZoneType.Library).size());
    }

    static void run(CastingTrace t) {
        for (String mode : List.of("returns", "demon-stays", "demon-leaves", "demon-enters", "fizzle", "eye")) {
            Game g = t.initAndCreateGame();
            Player caster = g.getPlayers().get(1), owner = g.getPlayers().get(0);
            caster.setTeam(1);
            owner.setTeam(0);
            caster.setLife(20, null);
            owner.setLife(20, null);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN2, caster);
            t.addCards("Mountain", 3, caster);
            Card victim = t.addCard(mode.equals("eye") ? "Pilgrim's Eye" : "Raving Oni-Slave", owner);
            Card demon = mode.equals("demon-stays") || mode.equals("demon-leaves")
                    ? t.addCard("Renegade Demon", owner) : null;
            t.finishSpyAction(g);
            if (!t.cast(t.addCardToZone("Chaos Warp", caster, ZoneType.Hand), caster, sa -> sa.getTargets().add(victim)))
                throw new AssertionError(mode);
            if (mode.equals("fizzle")) {
                t.addCard("Island", owner);
                if (!t.cast(t.addCardToZone("Unsummon", owner, ZoneType.Hand), owner, sa -> sa.getTargets().add(victim)))
                    throw new AssertionError("Unsummon");
                g.getStack().resolveStack();
            }
            t.finishSpyAction(g);
            trace(mode, "cast", g, owner);
            // A return to hand puts the Oni's leaves trigger above the original spell.
            if (mode.equals("fizzle")) { g.getStack().resolveStack(); t.finishSpyAction(g); }
            g.getStack().resolveStack();
            t.finishSpyAction(g);
            trace(mode, "warped", g, owner);
            if (mode.equals("demon-enters")) t.addCard("Renegade Demon", owner);
            if (mode.equals("demon-leaves")) g.getAction().moveToHand(demon, null);
            // Supply a legal choice while the returned Eye's search trigger is on the stack.
            if (mode.equals("eye")) t.addCardToZone("Island", owner, ZoneType.Library);
            t.finishSpyAction(g);
            while (!g.getStack().isEmpty()) { g.getStack().resolveStack(); t.finishSpyAction(g); }
            trace(mode, "done", g, owner);
        }
    }
}
