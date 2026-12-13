package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.undo.GameMemento;
import forge.game.undo.UndoManager;
import forge.game.zone.ZoneType;
import java.util.stream.Collectors;

final class UndoTrace {
    private static Game board(CastingTrace t) {
        Game g = t.initAndCreateGame();
        Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
        p.setTeam(1);
        q.setTeam(0);
        p.setLife(20, null);
        q.setLife(20, null);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
        t.addCard("Mountain", p);
        t.addCardToZone("Shock", p, ZoneType.Hand);
        t.addCardToZone("Forest", p, ZoneType.Library);
        t.finishSpyAction(g);
        return g;
    }

    private static String cards(Player p, ZoneType zone) {
        return p.getCardsIn(zone).stream().map(Card::getName).sorted().collect(Collectors.joining(","));
    }
    private static void trace(String stage, Game g) {
        Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
        System.out.printf("TRACE undo-%s|%d|%d|%d|%s|%s|%s|%d%n", stage, p.getLife(), q.getLife(),
            g.getStack().size(), cards(p, ZoneType.Hand), cards(p, ZoneType.Graveyard), cards(p, ZoneType.Library),
            p.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isTapped).count());
    }
    private static void restore(GameMemento m) {
        if (!m.restore() || !m.problems.isEmpty()) throw new AssertionError(m.problems.toString());
    }
    static void run(CastingTrace t) {
        Game g = board(t);
        Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
        GameMemento.Recorder h = new GameMemento.Recorder();
        GameMemento hand = h.capture(g);
        trace("hand", g);
        if (!t.cast(p.getCardsIn(ZoneType.Hand).get(0), p, sa -> sa.getTargets().add(q))) throw new AssertionError("cast");
        GameMemento stack = h.capture(g);
        trace("paid", g);
        t.finishStack(g);
        GameMemento resolved = h.capture(g);
        trace("resolved", g);
        restore(stack);
        trace("recover-stack", g);
        t.finishStack(g);
        trace("replay", g);
        restore(hand);
        trace("recover-hand", g);
        if (!t.cast(p.getCardsIn(ZoneType.Hand).get(0), p, sa -> sa.getTargets().add(p))) throw new AssertionError("branch cast");
        t.finishStack(g);
        h.capture(g);
        trace("branch", g);
        if (resolved.restore()) throw new AssertionError("restored abandoned checkpoint");
        trace("refused", g);
        priority(t);
    }
    private static void prompt(String stage, Game g) {
        Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
        UndoManager h = g.getUndoManager();
        System.out.printf("TRACE priority-%s|%d|%d|%d|%s|%s|%s%n", stage, p.getLife(), q.getLife(),
            h.depth(), h.canUndo(p), h.canUndo(q), h.whyNot());
    }
    private static void priority(CastingTrace t) {
        Game g = t.initAndCreateGame();
        Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
        p.setLife(20, null); q.setLife(20, null);
        t.addCardToZone("Forest",p,ZoneType.Library);
        UndoManager h = g.getUndoManager();
        h.checkpoint(g,p); prompt("first",g);
        p.setLife(17,null); h.checkpoint(g,p); prompt("second",g);
        h.requestUndo();
        if (!h.consumeRequest() || h.consumeRequest() || !h.undo(g)) throw new AssertionError("request");
        prompt("undo",g);
        h.checkpoint(g,p); prompt("restored-prompt",g);
        p.setLife(19,null); h.checkpoint(g,p); prompt("branch",g);
        p.drawCard(); prompt("draw",g);
        h.checkpoint(g,p); prompt("after-draw",g);
        h.checkpoint(g,q); prompt("other-player",g);
        h.setMode(UndoManager.Mode.SINGLE_STEP);
        h.checkpoint(g,q); q.setLife(16,null); h.checkpoint(g,q); q.setLife(15,null); h.checkpoint(g,q);
        prompt("single-step",g);
        if (!h.undo(g)) throw new AssertionError("single step");
        prompt("single-undo",g);
        h.setMode(UndoManager.Mode.OFF); h.checkpoint(g,q); prompt("off",g);
        h.setMode(UndoManager.Mode.FREE); h.checkpoint(g,p);
        p.setLife(18,null); h.checkpoint(g,p); p.setLife(17,null); h.checkpoint(g,p);
        prompt("free",g); if (!h.undo(g) || !h.undo(g)) throw new AssertionError("chained undo");
        prompt("twice",g); h.checkpoint(g,p);
        forge.util.MyRandom.getRandom().nextInt(); h.checkpoint(g,p); prompt("random",g);
        h.checkpoint(g,p);
        var rollback = h.markForRollback(g); p.setLife(3,null);
        if (!h.rollbackTo(g,rollback)) throw new AssertionError("rollback");
        prompt("rollback",g);
        for (int i=0;i<105;i++) h.checkpoint(g,p);
        prompt("cap",g);
    }
    static void benchmark(CastingTrace t) {
        Game g = board(t);
        Player p = g.getPlayers().get(1);
        for (int i = 0; i < 60; i++) t.addCardToZone("Forest", p, ZoneType.Library);
        GameMemento.Recorder h = new GameMemento.Recorder();
        GameMemento root = h.capture(g);
        for (int round = -1; round < 7; round++) {
            long start = System.nanoTime();
            for (int i = 0; i < 100; i++) {
                p.setLife(19, null);
                h.capture(g);
                restore(root);
                if (p.getLife() != 20) throw new AssertionError("life");
            }
            if (round >= 0) System.out.println("BENCH " + (System.nanoTime() - start));
        }
    }
}
