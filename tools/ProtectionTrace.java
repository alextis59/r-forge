package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import forge.game.ability.ApiType;
import java.util.List;
import java.util.stream.Collectors;

final class ProtectionTrace {
    private static String cards(Player p,ZoneType z) {
        return p.getCardsIn(z).stream().filter(c->!c.isPhasedOut()).map(c->c.getName()+
                (z==ZoneType.Battlefield && c.isTapped()?"(T)":"")).sorted().collect(Collectors.joining(","));
    }
    private static void trace(String mode,String step,Game g,Player p,Player q,Card hidden) {
        boolean seen=AiCardMemory.isRememberedCard(p,hidden,AiCardMemory.MemorySet.REVEALED_CARDS);
        System.out.printf("TRACE protection-%s-%s|%d|%d|%b|%b|%b|%s|%s|%s|%s|%s%n",mode,step,g.getStack().size(),
                q.getLife(),q.canPayLife(0,false,null),q.canPayLife(1,false,null),seen,
                cards(p,ZoneType.Hand),cards(q,ZoneType.Battlefield),cards(q,ZoneType.Graveyard),cards(q,ZoneType.Exile),cards(p,ZoneType.Graveyard));
    }
    static void run(CastingTrace t) {
        for (String mode:List.of("probe","peek","fizzle","emperion","fetch","counter-fetch")) {
            Game g=t.initAndCreateGame();
            Player p=g.getPlayers().get(1),q=g.getPlayers().get(0);
            p.setTeam(1);q.setTeam(0);p.setLife(20,null);q.setLife(20,null);
            Card hidden=t.addCardToZone("Hill Giant",q,ZoneType.Hand);
            t.addCardToZone("Forest",p,ZoneType.Library);
            t.addCardToZone("Plains",q,ZoneType.Library);
            t.addCard("Island",p);
            Card subject=null;
            if(mode.equals("fizzle"))t.addCards("Plains",3,q);
            if(mode.equals("emperion"))subject=t.addCard("Platinum Emperion",q);
            if(mode.endsWith("fetch"))subject=t.addCard("Evolving Wilds",q);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);t.finishSpyAction(g);
            if(mode.endsWith("fetch")){
                var search=subject.getSpellAbilities().stream().filter(a->a.getApi()==ApiType.ChangeZone).findFirst().orElseThrow();
                search.setActivatingPlayer(q);
                if(!((PlayerControllerAi)q.getController()).playWithRollback(search,a->{}))throw new AssertionError(mode);
                t.finishSpyAction(g);trace(mode,"paid",g,p,q,hidden);
                if(mode.equals("counter-fetch")){
                    var top=g.getStack().peekAbility();
                    if(!t.cast(t.addCardToZone("Stifle",p,ZoneType.Hand),p,a->a.getTargets().add(top)))throw new AssertionError(mode);
                }
            } else if(mode.equals("emperion")) {
                q.loseLife(3,false,false,null);q.gainLife(1,null,null);trace(mode,"locked",g,p,q,hidden);
                g.getAction().moveToHand(subject,null);t.finishSpyAction(g);
                q.loseLife(3,false,false,null);q.gainLife(1,null,null);
            } else {
                if(!t.cast(t.addCardToZone(mode.equals("peek")?"Peek":"Gitaxian Probe",p,ZoneType.Hand),p,
                        a->{a.resetTargets();a.getTargets().add(q);}))throw new AssertionError(mode);
                t.finishSpyAction(g);trace(mode,"paid",g,p,q,hidden);
                if(mode.equals("fizzle")){
                    if(!t.cast(t.addCardToZone("Teferi's Protection",q,ZoneType.Hand),q,null))throw new AssertionError(mode);
                    g.getStack().resolveStack();t.finishSpyAction(g);q.loseLife(3,false,false,null);q.gainLife(1,null,null);
                    trace(mode,"protected",g,p,q,hidden);
                }
            }
            t.finishStack(g);trace(mode,"done",g,p,q,hidden);
        }
    }
}
