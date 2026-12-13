package forge.ai;

import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.List;
import java.util.stream.Collectors;

final class UrzaTrace {
    private static String cards(Player p,ZoneType z) {
        return p.getCardsIn(z).stream().map(Card::getName).sorted().collect(Collectors.joining(","));
    }
    private static void trace(String mode,String step,Game g,Player p,Player q) {
        String field = p.getCardsIn(ZoneType.Battlefield).stream().filter(c->!c.isLand())
            .map(c->c.getName()+"/"+c.getCounters(CounterEnumType.LOYALTY)+"/"+c.isTapped()+"/"+c.isCommander())
            .sorted().collect(Collectors.joining(","));
        System.out.printf("TRACE urza-%s-%s|%d|%d|%s|%s|%s|%s|%s|%s|%s|%d%n",mode,step,g.getStack().size(),
            p.getLife(),field,cards(p,ZoneType.Hand),cards(p,ZoneType.Graveyard),cards(p,ZoneType.Exile),
            cards(q,ZoneType.Battlefield),cards(q,ZoneType.Graveyard),cards(q,ZoneType.Exile),
            p.getLandsInPlay().stream().filter(Card::isTapped).count());
    }
    private static void counter(CastingTrace t,Game g,Player q) {
        var top=g.getStack().peekAbility();
        if(!t.cast(t.addCardToZone("Stifle",q,ZoneType.Hand),q,sa->sa.getTargets().add(top))) throw new AssertionError("Stifle");
    }
    static void run(CastingTrace t) {
        for(String mode: List.of("meld","missing","stifle","source-gone","partner-gone","reduce","loot","soldiers","exile","ultimate","twice","stifle-loyalty")) {
            Game g=t.initAndCreateGame();
            Player p=g.getPlayers().get(1),q=g.getPlayers().get(0);
            p.setTeam(1);q.setTeam(0);
            p.setLife(20,null);q.setLife(20,null);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
            Card source=t.addCard("Urza, Lord Protector",p);
            Card stone=mode.equals("missing")?null:t.addCard("The Mightstone and Weakstone",p);
            if (mode.equals("ultimate")) t.addCard("Doubling Season",p);
            t.addCards("Plains",mode.equals("missing") ? 5 : 3,p);
            t.addCard("Island",q);
            Card bear=t.addCard("Grizzly Bears",q);
            t.addCard("Sol Ring",p);
            for (int i=0;i<8;i++) t.addCardToZone("Island",p,ZoneType.Library);
            t.finishSpyAction(g);
            var activation=source.getSpellAbilities().stream().filter(sa->sa.getApi()==ApiType.Meld).findFirst().orElseThrow();
            activation.setActivatingPlayer(p);
            if(!((PlayerControllerAi)p.getController()).playWithRollback(activation,null)) throw new AssertionError(mode);
            trace(mode,"paid",g,p,q);
            if(mode.equals("stifle")) counter(t,g,q);
            if(mode.equals("source-gone"))g.getAction().moveToHand(source,null);
            if(mode.equals("partner-gone"))g.getAction().moveToHand(stone,null);
            t.finishStack(g);
            trace(mode,"resolved",g,p,q);
            if(List.of("meld","missing","stifle","source-gone","partner-gone").contains(mode))continue;
            Card urza=p.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isPlaneswalker).findFirst().orElseThrow();
            ApiType api=switch(mode) {case "reduce"->ApiType.Effect;case "loot"->ApiType.Draw;case "exile"->ApiType.ChangeZone;case "ultimate"->ApiType.PumpAll;default->ApiType.Token;};
            var loyalty=urza.getSpellAbilities().stream().filter(sa->sa.getApi()==api).findFirst().orElseThrow();
            int attempts=mode.equals("twice")?3:1;
            for(int i=1;i<=attempts;i++) {
                loyalty.setActivatingPlayer(p);
                boolean allowed=loyalty.canPlay() && loyalty.checkRestrictions(urza,p);
                if(allowed && !((PlayerControllerAi)p.getController()).playWithRollback(loyalty,sa->{
                    if(api==ApiType.ChangeZone)sa.getTargets().add(bear);
                }))throw new AssertionError("loyalty "+mode);
                trace(mode,"activated"+i,g,p,q);
                if(mode.equals("stifle-loyalty"))counter(t,g,q);
                t.finishStack(g);
                trace(mode,"settled"+i,g,p,q);
            }
        }
        for(String mode: List.of("caster","golem","stone-mana","unrestricted-ability","cant-pay","draw-entry","shrink-entry")) {
            Game g=t.initAndCreateGame();
            Player p=g.getPlayers().get(1),q=g.getPlayers().get(0);
            p.setTeam(1);q.setTeam(0);
            p.setLife(20,null);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
            for(int i=0;i<6;i++)t.addCardToZone("Island",p,ZoneType.Library);
            if(mode.contains("entry")) {
                t.addCards("Plains",5,p);
                if(mode.equals("shrink-entry"))t.addCard("Serra Angel",q);
                if(!t.cast(t.addCardToZone("The Mightstone and Weakstone",p,ZoneType.Hand),p,sa->{}))throw new AssertionError(mode);
                g.getStack().resolveStack();t.finishSpyAction(g);
                trace(mode,"entered",g,p,q);
            } else {
                if(mode.equals("caster")||mode.equals("golem"))t.addCard("Urza, Lord Protector",p);
                else t.addCard("The Mightstone and Weakstone",p);
                if(mode.equals("unrestricted-ability")) {
                    Card tome=t.addCard("Jayemdae Tome",p);
                    t.addCard("Plains",p);t.addCard("Plains",p);
                    var draw=tome.getSpellAbilities().stream().filter(sa->sa.getApi()==ApiType.Draw).findFirst().orElseThrow();
                    draw.setActivatingPlayer(p);
                    if(!((PlayerControllerAi)p.getController()).playWithRollback(draw,null))throw new AssertionError(mode);
                } else {
                    if(mode.equals("caster"))t.addCard("Island",p);
                    if(mode.equals("golem"))t.addCards("Plains",2,p);
                    if(mode.equals("cant-pay"))t.addCard("Forest",p);
                    String spell=switch(mode){case "caster"->"Impulse";case "golem"->"Steel Golem";case "cant-pay"->"Centaur Courser";default->"Mind Stone";};
                    boolean paid=t.cast(t.addCardToZone(spell,p,ZoneType.Hand),p,sa->{});
                    if(paid==mode.equals("cant-pay"))throw new AssertionError(mode+" "+paid);
                }
                trace(mode,"paid",g,p,q);
            }
            t.finishStack(g);trace(mode,"settled",g,p,q);
        }
    }
}
