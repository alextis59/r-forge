package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.List;
import java.util.stream.Collectors;

final class BlinkTrace {
    private static String cards(Player p, ZoneType z) {
        return p.getCardsIn(z).stream().map(Card::getName).sorted().collect(Collectors.joining(","));
    }
    private static void trace(String mode, String step, Game g, Player p, Player q, String name, long initial) {
        String target = "absent";
        for (Player controller : List.of(p,q)) for (Card c : controller.getCardsIn(ZoneType.Battlefield)) {
            if (c.getName().equals(name)) target=(controller==p)+":"+(c.getOwner()==p)+":"+
                    (c.getGameTimestamp()!=initial)+":"+c.getCounters(CounterEnumType.LOYALTY);
        }
        System.out.printf("TRACE blink-%s-%s|%d|%s|%s|%s|%s|%s%n",mode,step,g.getStack().size(),
                target,cards(p,ZoneType.Hand),cards(q,ZoneType.Hand),cards(p,ZoneType.Exile),cards(q,ZoneType.Exile));
    }
    static long benchmark(CastingTrace t) {
        Game g=t.initAndCreateGame();
        Player p=g.getPlayers().get(1),q=g.getPlayers().get(0);
        p.setTeam(1);q.setTeam(0);p.setLife(20,null);q.setLife(20,null);
        Card walker=t.addCard("Saheeli Rai",p), guardian=t.addCard("Felidar Guardian",p);
        walker.addCounterInternal(CounterEnumType.LOYALTY,3-walker.getCounters(CounterEnumType.LOYALTY),p,false,null,null);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);t.finishSpyAction(g);
        var copy=walker.getSpellAbilities().stream().filter(a->a.getApi()==forge.game.ability.ApiType.CopyPermanent).findFirst().orElseThrow();
        long started=System.nanoTime();
        copy.setActivatingPlayer(p);
        if(!((PlayerControllerAi)p.getController()).playWithRollback(copy,a->a.getTargets().add(guardian))) throw new AssertionError("copy");
        t.finishStack(g);
        long elapsed=System.nanoTime()-started;
        boolean fresh=p.getCardsIn(ZoneType.Battlefield).stream().anyMatch(c->c.getName().equals("Saheeli Rai")
                && c.getGameTimestamp()!=walker.getGameTimestamp() && c.getCounters(CounterEnumType.LOYALTY)==3);
        if(!fresh || p.getCardsIn(ZoneType.Battlefield).stream().filter(c->c.isToken() && c.isArtifact()
                && c.hasKeyword(forge.game.keyword.Keyword.HASTE) && c.getName().equals("Felidar Guardian")).count()!=1 || !g.getStack().isEmpty())
            throw new AssertionError("incomplete Saheeli and Guardian loop");
        return elapsed;
    }
    static void run(CastingTrace t) {
        for (String mode : List.of("guardian","angel","lost","lost-source","stifle","stolen","none")) {
            Game g=t.initAndCreateGame();
            Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0); p.setLife(20,null); q.setLife(20,null);
            boolean angel=mode.equals("angel") || mode.equals("none");
            String sourceName=angel?"Restoration Angel":"Felidar Guardian";
            String name=angel?(mode.equals("none")?"Universal Automaton":"Wall of Omens"):"Saheeli Rai";
            Card subject=t.addCard(name,mode.equals("stolen")?q:p);
            long initial=subject.getGameTimestamp();
            if (!angel) subject.addCounterInternal(CounterEnumType.LOYALTY,1-subject.getCounters(CounterEnumType.LOYALTY),p,false,null,null);
            if(mode.equals("stolen")) {
                subject.addTempController(p,g.getNextTimestamp());g.getAction().controllerChangeZoneCorrection(subject);
            }
            t.addCards("Plains",4,p);
            t.addCard("Island",q);
            t.addCardToZone("Forest",p,ZoneType.Library);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);t.finishSpyAction(g);
            if (!t.cast(t.addCardToZone(sourceName,p,ZoneType.Hand),p,null)) throw new AssertionError(mode);
            g.getStack().resolveStack();t.finishSpyAction(g);
            trace(mode,"entered",g,p,q,name,initial);
            if (mode.equals("lost")) g.getAction().moveToHand(subject,null);
            if (mode.equals("lost-source")) {
                Card host=p.getCardsIn(ZoneType.Battlefield).stream().filter(c->c.getName().equals(sourceName)).findFirst().orElseThrow();
                g.getAction().moveToHand(host,null);
            }
            if (mode.equals("stifle")) {
                var trigger=g.getStack().peekAbility();
                if(!t.cast(t.addCardToZone("Stifle",q,ZoneType.Hand),q,sa->sa.getTargets().add(trigger))) throw new AssertionError(mode);
            }
            t.finishSpyAction(g);
            if (!g.getStack().isEmpty()) {g.getStack().resolveStack();t.finishSpyAction(g);}
            trace(mode,"resolved",g,p,q,name,initial);
            t.finishStack(g);trace(mode,"done",g,p,q,name,initial);
        }
    }
}
