package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.List;

final class WarpCastTrace {
    private static void trace(String mode, String step, Game g, Player p) {
        var exile = p.getCardsIn(ZoneType.Exile);
        long permits = exile.stream().filter(c -> !c.mayPlay(p).isEmpty()).count();
        long effects = p.getCardsIn(ZoneType.Command).stream().filter(c -> c.getName().startsWith("Warped ")).count();
        long board = p.getCreaturesInPlay().stream().filter(c -> c.getName().equals("Starfield Shepherd")).count();
        String hand = String.join(",",p.getCardsIn(ZoneType.Hand).stream().map(Card::getName).sorted().toList());
        System.out.printf("TRACE warp-%s-%s|%d|%d|%d|%d|%d|%s%n",mode,step,g.getStack().size(),board,exile.size(),effects,permits,hand);
    }

    static void run(CastingTrace t) {
        for (String mode : List.of("creature","basic","empty","stifle","bounce","counter")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
            for (int i=0; i<10; i++) t.addCardToZone("Mountain",p,ZoneType.Library);
            if (!mode.equals("empty")) t.addCardToZone(mode.equals("basic") ? "Snow-Covered Plains" : "Llanowar Elves",p,ZoneType.Library);
            t.addCards("Plains",8,p);
            t.addCards("Island",2,q);
            t.addCard("Momo, Friendly Flier",p);
            Card shepherd = t.addCardToZone("Starfield Shepherd",p,ZoneType.Hand);
            var warp = shepherd.getSpellAbilities().stream().filter(sa -> sa.isWarp()).findFirst().orElseThrow();
            warp.setActivatingPlayer(p);
            if (!((PlayerControllerAi)p.getController()).playWithRollback(warp,null)) throw new AssertionError(mode);
            System.out.printf("TRACE warp-%s-cost|%d%n",mode,p.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.isLand() && c.isTapped()).count());
            if (mode.equals("counter")) {
                var spell = g.getStack().peekAbility();
                if (!t.cast(t.addCardToZone("Counterspell",q,ZoneType.Hand),q,sa -> sa.getTargets().add(spell))) throw new AssertionError(mode);
            }
            t.finishStack(g);
            trace(mode,"entered",g,p);
            if (mode.equals("bounce")) {
                Card body = p.getCreaturesInPlay().stream().filter(c -> c.getName().equals("Starfield Shepherd")).findFirst().orElseThrow();
                if (!t.cast(t.addCardToZone("Unsummon",q,ZoneType.Hand),q,sa -> sa.getTargets().add(body))) throw new AssertionError(mode);
                t.finishStack(g);
            }
            g.getPhaseHandler().devModeSet(PhaseType.MAIN2,p);
            if (!g.getPhaseHandler().devAdvanceToPhase(PhaseType.END_OF_TURN,() -> t.finishStack(g))) throw new AssertionError(mode);
            t.finishSpyAction(g);
            if (mode.equals("stifle")) {
                var trigger = g.getStack().peekAbility();
                if (!t.cast(t.addCardToZone("Stifle",q,ZoneType.Hand),q,sa -> sa.getTargets().add(trigger))) throw new AssertionError(mode);
            }
            t.finishStack(g);
            trace(mode,"end",g,p);
            if (!p.getCardsIn(ZoneType.Exile).isEmpty()) {
                g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p,3);
                g.getAction().checkStaticAbilities();
                trace(mode,"later",g,p);
                Card c = p.getCardsIn(ZoneType.Exile).getFirst();
                var recast = c.getAllPossibleAbilities(p,false).stream().filter(sa -> sa.getMayPlay()!=null && !sa.isWarp()).findFirst().orElseThrow();
                recast.setActivatingPlayer(p);
                if (!((PlayerControllerAi)p.getController()).playWithRollback(recast,null)) throw new AssertionError("recast "+mode);
                t.finishStack(g);
                trace(mode,"recast",g,p);
            }
        }
    }
}
