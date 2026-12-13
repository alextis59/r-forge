package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.keyword.Keyword;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.List;
import java.util.stream.Collectors;

final class SaheeliTrace {
    private static String names(Player p,ZoneType z) {
        return p.getCardsIn(z).stream().map(Card::getName).sorted().collect(Collectors.joining(","));
    }
    private static void trace(String mode,String step,Game g,Player p,Player q) {
        String board=p.getCardsIn(ZoneType.Battlefield).stream()
                .map(b->b.getName()+":"+b.getCounters(CounterEnumType.LOYALTY)+":"+b.isToken()+":"+b.isArtifact()+":"+b.hasKeyword(Keyword.HASTE))
                .sorted().collect(Collectors.joining(","));
        System.out.printf("TRACE saheeli-%s-%s|%d|%d|%s|%s|%s|%s%n",mode,step,g.getStack().size(),q.getLife(),
                board,names(p,ZoneType.Library),names(p,ZoneType.Graveyard),names(p,ZoneType.Hand));
    }
    private static void stifle(CastingTrace t, Game g,Player q) {
        var ability=g.getStack().peekAbility();
        if (!t.cast(t.addCardToZone("Stifle",q,ZoneType.Hand),q,sa->sa.getTargets().add(ability))) throw new AssertionError("Stifle");
    }
    static void run(CastingTrace t) {
        for (String mode : List.of("scry","copy","copy-rock","lost","stifle","stifle-exile","search","stifle-search")) {
            Game g=t.initAndCreateGame();
            Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
            p.setTeam(1);q.setTeam(0);p.setLife(20,null);q.setLife(20,null);
            boolean search=mode.endsWith("search");
            Card walker=t.addCard("Saheeli Rai",p);
            walker.addCounterInternal(CounterEnumType.LOYALTY,(search?7:3)-walker.getCounters(CounterEnumType.LOYALTY),p,false,null,null);
            Card target=t.addCard(mode.equals("copy-rock")?"Sol Ring":"Grizzly Bears",p);
            t.addCard("Island",q);
            for (String n : search?List.of("Forest","Sol Ring","Sol Ring","Ornithopter"):List.of("Forest")) t.addCardToZone(n,p,ZoneType.Library);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN2,p);
            t.finishSpyAction(g);
            int i=search?2:mode.equals("scry")?0:1;
            var ability=walker.getSpellAbilities().stream().filter(a->a.isActivatedAbility() && a.hasParam("Planeswalker")).toList().get(i);
            ability.setActivatingPlayer(p);
            if (!((PlayerControllerAi)p.getController()).playWithRollback(ability,a->{if(i==1)a.getTargets().add(target);})) throw new AssertionError(mode);
            t.finishSpyAction(g);
            trace(mode,"paid",g,p,q);
            if (mode.equals("lost")) {g.getAction().moveToHand(target,null);t.finishSpyAction(g);}
            if (mode.equals("stifle") || mode.equals("stifle-search")) stifle(t,g,q);
            t.finishStack(g);trace(mode,"resolved",g,p,q);
            if (List.of("copy","copy-rock","stifle-exile").contains(mode)) {
                if (!g.getPhaseHandler().devAdvanceToPhase(PhaseType.END_OF_TURN,()->t.finishStack(g))) throw new AssertionError("end");
                t.finishSpyAction(g);trace(mode,"end",g,p,q);
                if (mode.equals("stifle-exile")) stifle(t,g,q);
                t.finishStack(g);trace(mode,"done",g,p,q);
            }
        }
    }
}
