package forge.ai;

import forge.game.Game;
import forge.game.ability.AbilityKey;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.trigger.TriggerType;
import forge.game.zone.ZoneType;
import java.util.ArrayList;
import java.util.List;
import java.util.stream.Collectors;

final class TitaniaTrace {
    private static final String TITANIA = "Titania, Voice of Gaea";
    private static final String ARGOTH = "Argoth, Sanctum of Nature";
    private static final String AVATAR = "Titania, Gaea Incarnate";
    private static String cards(Player p, ZoneType z) {
        return p.getCardsIn(z).stream().map(Card::getName).sorted().collect(Collectors.joining(","));
    }
    private static void trace(String mode, String step, Game game, Player p) {
        var field = new ArrayList<String>();
        for (Card c : p.getCardsIn(ZoneType.Battlefield)) {
            String body = c.isCreature() ? c.getNetPower()+"/"+c.getNetToughness() : "-";
            field.add(c.getName()+"/"+body+"/"+c.isLand()+"/"+c.isTapped()+"/"+c.hasKeyword("Haste")+"/"+c.getCounters(CounterEnumType.P1P1));
        }
        field.sort(null);
        System.out.printf("TRACE titania-%s-%s|%d|%d|%s|%s|%s|%s%n",mode,step,game.getStack().size(),
            p.getLife(),String.join(",",field),cards(p,ZoneType.Hand),cards(p,ZoneType.Graveyard),cards(p,ZoneType.Exile));
    }
    private static void stifle(CastingTrace t, Game g, Player q) {
        var ability = g.getStack().peekAbility();
        if (!t.cast(t.addCardToZone("Stifle",q,ZoneType.Hand),q,sa -> sa.getTargets().add(ability))) throw new AssertionError("Stifle");
    }
    private static void upkeep(CastingTrace t, Game g, Player p) {
        g.getPhaseHandler().devModeSet(PhaseType.UPKEEP,p);
        g.getTriggerHandler().resetActiveTriggers();
        var params = AbilityKey.newMap();
        params.put(AbilityKey.Phase,PhaseType.UPKEEP);
        params.put(AbilityKey.Player,p);
        g.getTriggerHandler().runTrigger(TriggerType.Phase,params,false);
        t.finishSpyAction(g);
    }

    static void run(CastingTrace t) {
        for (String mode : List.of("meld","three","no-partner","stifle","stifle-return","land-gone","partner-gone","animate","stifle-animate","animate-gone")) {
            Game g = t.initAndCreateGame();
            Player p=g.getPlayers().get(1),q=g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0); p.setLife(20,null);
            t.addCard(TITANIA,p);
            if (!mode.equals("no-partner")) t.addCard(ARGOTH,p);
            t.addCard("Island",q);
            Card target=t.addCard("Forest",p);
            if (mode.contains("animate")) t.addCards("Forest",3,p);
            Card grave=t.addCardToZone("Swamp",p,ZoneType.Graveyard);
            t.addCardToZone("Forest",p,ZoneType.Graveyard);
            t.addCardToZone("Mountain",p,ZoneType.Graveyard);
            if (!mode.equals("three")) t.addCardToZone("Plains",p,ZoneType.Graveyard);
            t.addCardToZone("Grizzly Bears",p,ZoneType.Graveyard);
            t.addCardToZone("Island",q,ZoneType.Graveyard);
            t.finishSpyAction(g);
            upkeep(t,g,p);
            trace(mode,"upkeep",g,p);
            if (mode.equals("stifle")) stifle(t,g,q);
            if (mode.equals("land-gone")) g.getAction().exile(grave,null,null);
            if (mode.equals("partner-gone")) {
                Card land=p.getCardsIn(ZoneType.Battlefield).stream().filter(c->c.getName().equals(ARGOTH)).findFirst().orElseThrow();
                g.getAction().moveToHand(land,null);
            }
            if (!g.getStack().isEmpty()) {g.getStack().resolveStack();t.finishSpyAction(g);}
            trace(mode,"after-meld",g,p);
            if (mode.equals("stifle-return")) stifle(t,g,q);
            t.finishStack(g);
            trace(mode,"returned",g,p);
            if (mode.contains("animate")) {
                g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
                Card host=p.getCreaturesInPlay().stream().filter(c->c.getName().equals(AVATAR)).findFirst().orElseThrow();
                var put=host.getSpellAbilities().stream().filter(sa->sa.getApi()==ApiType.PutCounter).findFirst().orElseThrow();
                put.setActivatingPlayer(p);
                if (!((PlayerControllerAi)p.getController()).playWithRollback(put,sa->sa.getTargets().add(target))) throw new AssertionError("animate");
                trace(mode,"paid",g,p);
                if (mode.equals("stifle-animate")) stifle(t,g,q);
                if (mode.equals("animate-gone")) g.getAction().moveToHand(target,null);
                t.finishStack(g);
                trace(mode,"animated",g,p);
            }
        }
        for (String mode : List.of("land-alone","land-green","land-nonlegend","bear","bear-stifle","mill-one","mill-three","mill-none")) {
            Game g=t.initAndCreateGame();
            Player p=g.getPlayers().get(1),q=g.getPlayers().get(0);
            p.setTeam(1);q.setTeam(0);p.setLife(20,null);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
            if (mode.equals("land-green")||mode.startsWith("mill")) t.addCard(TITANIA,p);
            if (mode.equals("land-nonlegend")) t.addCard("Grizzly Bears",p);
            if (mode.startsWith("land")) {
                Card card=t.addCardToZone(ARGOTH,p,ZoneType.Hand);
                if (p.playLand(card,null) == null) throw new AssertionError(mode);
                t.finishStack(g);
                trace(mode,"entered",g,p);
                continue;
            }
            Card argoth=t.addCard(ARGOTH,p);
            t.addCards("Forest",4,p);
            t.addCard("Island",q);
            for (int i=0;i<3;i++) {
                boolean land=mode.equals("mill-three") || mode.equals("mill-one") && i==0;
                t.addCardToZone(land?"Forest":"Grizzly Bears",p,ZoneType.Library);
            }
            t.finishSpyAction(g);
            var ability=argoth.getSpellAbilities().stream().filter(sa->sa.getApi()==ApiType.Token).findFirst().orElseThrow();
            ability.setActivatingPlayer(p);
            if (!((PlayerControllerAi)p.getController()).playWithRollback(ability,null)) throw new AssertionError("Bear");
            trace(mode,"paid",g,p);
            if (mode.equals("bear-stifle")) stifle(t,g,q);
            if (!g.getStack().isEmpty()) {g.getStack().resolveStack();t.finishSpyAction(g);}
            trace(mode,"milled",g,p);
            t.finishStack(g);
            trace(mode,"settled",g,p);
        }
    }
}
