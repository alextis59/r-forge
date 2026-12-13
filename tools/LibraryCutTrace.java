package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.List;
import java.util.stream.Collectors;

final class LibraryCutTrace {
    private static String library(Player p) {
        String cards = p.getCardsIn(ZoneType.Library).stream().map(Card::getName).collect(Collectors.joining(","));
        long hidden = p.getCardsIn(ZoneType.Exile).stream().filter(Card::isFaceDown).count();
        return cards + "/" + hidden + "/" + (p.getCardsIn(ZoneType.Exile).size() - hidden);
    }

    private static void state(String mode, String step, Game g, Player p, Player q) {
        String board = p.getCreaturesInPlay().stream().map(c -> c.getName() + "/" + c.getNetPower()
            + "/" + c.getNetToughness() + "/" + c.getType().hasSubtype("Demon") + "/" + c.getType().hasSubtype("Hero")).collect(Collectors.joining(","));
        System.out.println("TRACE library-cut-" + mode + "-" + step + "|" + g.getStack().size()
            + "|" + library(p) + "|" + library(q) + "|" + q.getCardsIn(ZoneType.Graveyard).stream()
                .filter(c -> c.getName().equals("Doomsday Excruciator")).count() + "|" + board);
    }

    static void run(CastingTrace t) throws ReflectiveOperationException {
        for (String mode : List.of("cast","stifled","short","copy","reanimated")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0); p.setLife(20,null); q.setLife(20,null);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN2,p);
            t.addCards("Swamp",6,p); t.addCard("Island",p); t.addCard("Island",q);
            for (Player side : List.of(p,q)) {
                for (String n : List.of("Plains","Island","Swamp","Mountain","Forest","Grizzly Bears","Forest","Island","Mountain")) {
                    if (mode.equals("short") && side == q && q.getCardsIn(ZoneType.Library).size() == 3) break;
                    t.addCardToZone(n,side,ZoneType.Library);
                }
            }
            Card yard = t.addCardToZone("Doomsday Excruciator",q,ZoneType.Graveyard);
            String name = mode.equals("copy") ? "Superior Spider-Man" : mode.equals("reanimated") ? "Reanimate" : "Doomsday Excruciator";
            Card spell = t.addCardToZone(name,p,ZoneType.Hand);
            if (!t.cast(spell,p,mode.equals("reanimated") ? sa -> sa.getTargets().add(yard) : null)) throw new AssertionError(mode);
            g.getStack().resolveStack(); t.finishSpyAction(g);
            state(mode,"entered",g,p,q);
            if (mode.equals("stifled")) {
                var trigger = g.getStack().peekAbility();
                if (!t.cast(t.addCardToZone("Stifle",q,ZoneType.Hand),q,sa -> sa.getTargets().add(trigger))) throw new AssertionError(mode);
            }
            if (!g.getStack().isEmpty()) { g.getStack().resolveStack(); t.finishSpyAction(g); }
            state(mode,"first",g,p,q);
            t.finishStack(g);
            state(mode,"settled",g,p,q);
            g.getPhaseHandler().devModeSet(PhaseType.UPKEEP,p,3);
            g.getTriggerHandler().resetActiveTriggers();
            g.getTriggerHandler().runTrigger(forge.game.trigger.TriggerType.Phase,forge.game.ability.AbilityKey.mapFromPlayer(p),false);
            t.finishSpyAction(g);
            if (g.getStack().isEmpty()) throw new AssertionError("missing upkeep draw in " + mode);
            state(mode,"upkeep",g,p,q);
            t.finishStack(g);
            state(mode,"drawn",g,p,q);
        }
        cutPlan(t);
        bringer(t);
        cryomancer(t);
    }

    private static void cutPlan(CastingTrace t) throws ReflectiveOperationException {
        Game g=t.initAndCreateGame();
        Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
        p.setTeam(1); q.setTeam(0);
        var fixture=FlatMonteCarloStandardMetaTest.class.getDeclaredField("DIMIR_EXCRUCIATOR");
        fixture.setAccessible(true);
        for (String line : ((String)fixture.get(null)).split("\n")) {
            int space=line.indexOf(' ');
            for (int i=0;i<Integer.parseInt(line.substring(0,space));i++)
                t.addCardToZone(line.substring(space+1),p,ZoneType.Library);
        }
        for (int i=0;i<9;i++) t.addCardToZone("Island",q,ZoneType.Library);
        var plan=forge.ai.simulation.DeckPlan.forSetting("auto",p).combos;
        var cut=t.addCardToZone("Doomsday Excruciator",p,ZoneType.Graveyard);
        var other=t.addCardToZone("Seasoned Cryomancer",p,ZoneType.Graveyard);
        var spider=t.addCardToZone("Superior Spider-Man",p,ZoneType.Hand);
        for (String step : List.of("unsafe","ready","six","three","one","empty")) {
            if (step.equals("ready")) t.addCard("Restless Reef",p);
            if (step.equals("six")) {trim(p,6);trim(q,6);}
            if (step.equals("three")) trim(q,3);
            if (step.equals("one")) trim(p,1);
            if (step.equals("empty")) trim(q,0);
            var cast=spider.getFirstSpellAbility();
            cast.setActivatingPlayer(p);
            String guard=forge.ai.simulation.ComboGuard.problem(p,cast,null,plan);
            System.out.println("TRACE library-cut-plan-"+step+"|"+plan.libraryCutSafe(p)+"|"+plan.term(p)
                +"|"+plan.cloneChoice(p,List.of(cut,other)).getName()+"|"+(guard==null?"ok":guard));
        }
    }

    private static void trim(Player p,int n) {
        while (p.getCardsIn(ZoneType.Library).size()>n)
            p.getZone(ZoneType.Library).remove(p.getCardsIn(ZoneType.Library).getFirst());
    }

    private static void bringer(CastingTrace t) {
        Game g=t.initAndCreateGame();
        Player p=g.getPlayers().get(1),q=g.getPlayers().get(0);
        p.setTeam(1);q.setTeam(0);p.setLife(20,null);q.setLife(20,null);
        t.addCards("Swamp",8,p);
        t.addCard("Darksteel Myr",p); t.addCard("White Knight",q);
        t.addCardToZone("Grizzly Bears",p,ZoneType.Graveyard);
        t.addCardToZone("Doomsday Excruciator",q,ZoneType.Graveyard);
        for (int i=0;i<9;i++) t.addCardToZone("Swamp",q,ZoneType.Library);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN2,p);
        if (!t.cast(t.addCardToZone("Bringer of the Last Gift",p,ZoneType.Hand),p,null)) throw new AssertionError("bringer");
        for (String step : List.of("entry","return")) {
            g.getStack().resolveStack();t.finishSpyAction(g);
            String zones=List.of(p,q).stream().map(side->side.getCreaturesInPlay().stream()
                .map(Card::getName).sorted().collect(Collectors.joining(","))+"/"+side.getCardsIn(ZoneType.Graveyard)
                .stream().map(Card::getName).sorted().collect(Collectors.joining(","))).collect(Collectors.joining("|"));
            System.out.println("TRACE library-cut-bringer-"+step+"|"+g.getStack().size()+"|"+zones+"|"+q.getCardsIn(ZoneType.Library).size());
        }
    }

    private static void cryoState(String mode,String step,Game g,Player p,Card host) {
        String cards=p.getCardsIn(ZoneType.Graveyard).stream().map(Card::getName).sorted().collect(Collectors.joining(","));
        System.out.println("TRACE cryomancer-"+mode+"-"+step+"|"+g.getStack().size()+"|"+p.getCardsIn(ZoneType.Hand).size()
            +"|"+cards+"|"+host.isTapped()+"|"+host.getCounters(CounterEnumType.STUN));
    }

    private static void cryomancer(CastingTrace t) {
        for (String mode : List.of("land","nonland","double","prevent","stifle")) {
            Game g=t.initAndCreateGame();
            Player p=g.getPlayers().get(1),q=g.getPlayers().get(0);
            p.setTeam(1);q.setTeam(0);p.setLife(20,null);q.setLife(20,null);
            t.addCards("Island",5,p); t.addCard("Island",q);
            if(mode.equals("double")) t.addCard("Doubling Season",q);
            if(mode.equals("prevent")) t.addCard("Solemnity",q);
            t.addCardToZone(mode.equals("land")?"Forest":"Lightning Bolt",p,ZoneType.Library);
            t.addCardToZone("Mountain",p,ZoneType.Library);
            Card host=t.addCard("Shivan Dragon",q);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN2,p);
            if(!t.cast(t.addCardToZone("Seasoned Cryomancer",p,ZoneType.Hand),p,null)) throw new AssertionError(mode);
            g.getStack().resolveStack();t.finishSpyAction(g);cryoState(mode,"entry",g,p,host);
            g.getStack().resolveStack();t.finishSpyAction(g);cryoState(mode,"discarded",g,p,host);
            if(mode.equals("stifle")){
                var trigger=g.getStack().peekAbility();
                if(!t.cast(t.addCardToZone("Stifle",q,ZoneType.Hand),q,sa->sa.getTargets().add(trigger))) throw new AssertionError(mode);
            }
            t.finishStack(g);cryoState(mode,"settled",g,p,host);
            host.untap(); t.finishSpyAction(g);cryoState(mode,"untap",g,p,host);
        }
        for(boolean counter : List.of(false,true)){
            Game g=t.initAndCreateGame();
            Player p=g.getPlayers().get(1),q=g.getPlayers().get(0);
            p.setTeam(1);q.setTeam(0);p.setLife(20,null);q.setLife(20,null);
            t.addCards("Island",5,p);t.addCard("Island",q);
            t.addCardToZone("Forest",p,ZoneType.Library);t.addCardToZone("Forest",p,ZoneType.Library);
            Card c=t.addCardToZone("Seasoned Cryomancer",p,ZoneType.Graveyard);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN2,q);
            var draw=c.getSpellAbilities().stream().filter(a->a.isActivatedAbility() && a.getApi()==forge.game.ability.ApiType.Draw).findFirst().orElseThrow();
            draw.setActivatingPlayer(p);
            if(!((PlayerControllerAi)p.getController()).playWithRollback(draw,null))throw new AssertionError("exile to draw");
            if(counter){
                var ability=g.getStack().peekAbility();
                if(!t.cast(t.addCardToZone("Stifle",q,ZoneType.Hand),q,sa->sa.getTargets().add(ability)))throw new AssertionError("stifle draw");
            }
            t.finishStack(g);
            System.out.println("TRACE cryomancer-grave-"+counter+"|"+p.getCardsIn(ZoneType.Hand).size()+"|"+p.getCardsIn(ZoneType.Exile).size());
        }
    }
}
