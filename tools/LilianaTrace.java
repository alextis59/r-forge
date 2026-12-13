package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.List;
import java.util.stream.Collectors;

final class LilianaTrace {
    private static String cards(Player p,ZoneType z) {
        return p.getCardsIn(z).stream().filter(c->!c.isPhasedOut()).map(Card::getName).sorted().collect(Collectors.joining(","));
    }
    private static void trace(String mode,String step,Game g,Player p,Player q) {
        System.out.printf("TRACE liliana-%s-%s|%d|%s|%s|%s|%s|%s|%s%n",mode,step,g.getStack().size(),
                cards(p,ZoneType.Hand),cards(q,ZoneType.Hand),cards(q,ZoneType.Battlefield),
                cards(p,ZoneType.Graveyard),cards(q,ZoneType.Graveyard),cards(p,ZoneType.Exile));
    }
    static void run(CastingTrace t) {
        for (String mode:List.of("discard","empty","madness","edict","self","no-creature","piles","single","creatures","tie","stifle","protected")) {
            Game g=t.initAndCreateGame();
            Player p=g.getPlayers().get(1),q=g.getPlayers().get(0);
            p.setTeam(1);q.setTeam(0);p.setLife(20,null);q.setLife(20,null);
            int i=List.of("discard","empty","madness").contains(mode)?0:List.of("edict","self","no-creature","protected").contains(mode)?1:2;
            Card walker=t.addCard("Liliana of the Veil",p);
            walker.addCounterInternal(CounterEnumType.LOYALTY,6-walker.getCounters(CounterEnumType.LOYALTY),p,false,null,null);
            switch (mode) {
                case "discard", "madness" -> {t.addCardToZone(mode.equals("discard")?"Island":"Fiery Temper",p,ZoneType.Hand);t.addCardToZone("Plains",q,ZoneType.Hand);}
                case "edict" -> {t.addCard("Slippery Bogle",q);t.addCard("Hill Giant",q);}
                case "self" -> t.addCard("Grizzly Bears",p);
                case "no-creature" -> t.addCard("Forest",q);
                case "single" -> t.addCard("Craw Wurm",q);
                case "tie" -> t.addCards("Forest",2,q);
                case "creatures" -> {for(String n:List.of("Grizzly Bears","Hill Giant","Ornithopter","Craw Wurm"))t.addCard(n,q);}
                case "piles","stifle" -> {
                    for(String n:List.of("Forest","Hill Giant","Ornithopter","Craw Wurm","Sol Ring"))t.addCard(n,q);
                    if(mode.equals("stifle"))t.addCard("Island",q);
                }
                case "protected" -> {t.addCard("Grizzly Bears",q);t.addCards("Plains",3,q);}
            }
            t.addCardToZone("Forest",p,ZoneType.Library);t.addCardToZone("Forest",q,ZoneType.Library);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);t.finishSpyAction(g);
            var ability=walker.getSpellAbilities().stream().filter(a->a.isActivatedAbility() && a.hasParam("Planeswalker")).toList().get(i);
            ability.setActivatingPlayer(p);
            if(!((PlayerControllerAi)p.getController()).playWithRollback(ability,a->{if(i!=0){a.resetTargets();a.getTargets().add(mode.equals("self")?p:q);}})) throw new AssertionError(mode);
            t.finishSpyAction(g);trace(mode,"paid",g,p,q);
            if(mode.equals("stifle")) {
                var top=g.getStack().peekAbility();
                if(!t.cast(t.addCardToZone("Stifle",q,ZoneType.Hand),q,a->a.getTargets().add(top))) throw new AssertionError(mode);
            }
            if(mode.equals("protected") && !t.cast(t.addCardToZone("Teferi's Protection",q,ZoneType.Hand),q,null)) throw new AssertionError(mode);
            g.getStack().resolveStack();t.finishSpyAction(g);trace(mode,"resolved",g,p,q);
            t.finishStack(g);trace(mode,"done",g,p,q);
        }
    }
}
