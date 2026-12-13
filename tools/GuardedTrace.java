package forge.ai;

import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;
import java.util.stream.Collectors;

final class GuardedTrace {
    private static void setup(CastingTrace t, Game g, Player p) {
        p.setTeam(1);
        g.getPlayers().get(0).setTeam(0);
        for (Player who : g.getPlayers()) who.setLife(20, null);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
        t.finishSpyAction(g);
    }

    private static String names(Player p, ZoneType z) {
        return p.getCardsIn(z).stream().map(Card::getName).sorted().collect(Collectors.joining(","));
    }

    private static void tutor(CastingTrace t, String name, List<String> library) {
        Game g = t.initAndCreateGame();
        Player p = g.getPlayers().get(1);
        setup(t,g,p);
        for (String land : List.of("Forest","Island","Swamp","Plains")) t.addCard(land,p);
        for (String card : library) t.addCardToZone(card,p,ZoneType.Library);
        Card card = t.addCardToZone(name,p,ZoneType.Hand);
        if (!t.cast(card,p,null)) throw new AssertionError(name);
        t.finishStack(g);
        var lib = p.getCardsIn(ZoneType.Library);
        System.out.printf("TRACE tutor-top-%s|%s|%s|%d|%d|%d%n",name,lib.isEmpty() ? "-" : lib.getFirst().getName(),names(p,ZoneType.Library),p.getCardsIn(ZoneType.Hand).size(),p.getLife(),g.getStack().size());
    }

    private static void refill(CastingTrace t, int held) {
        Game g = t.initAndCreateGame();
        Player p = g.getPlayers().get(1);
        setup(t,g,p);
        t.addCards("Wastes",10,p);
        for (int i=0;i<held;i++) t.addCardToZone("Forest",p,ZoneType.Hand);
        for (int i=0;i<12;i++) t.addCardToZone("Swamp",p,ZoneType.Library);
        Card kozilek = t.addCardToZone("Kozilek, the Great Distortion",p,ZoneType.Hand);
        if (!t.cast(kozilek,p,null)) throw new AssertionError("cast Kozilek");
        t.finishSpyAction(g);
        for (String stage : List.of("cast","resolved")) {
            if (stage.equals("resolved")) t.finishStack(g);
            System.out.printf("TRACE kozilek-cast-%d-%s|%d|%d|%d|%d%n",held,stage,p.getCardsIn(ZoneType.Hand).size(),p.getCardsIn(ZoneType.Library).size(),p.getCreaturesInPlay().size(),g.getStack().size());
        }
    }

    private static void counter(CastingTrace t) {
        Game g = t.initAndCreateGame();
        Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
        setup(t,g,p);
        Card kozilek = t.addCard("Kozilek, the Great Distortion",p);
        for (String name : List.of("Island","Rampant Growth","Grizzly Bears")) t.addCardToZone(name,p,ZoneType.Hand);
        t.addCards("Forest",2,q);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN2,q);
        if (!t.cast(t.addCardToZone("Grizzly Bears",q,ZoneType.Hand),q,null)) throw new AssertionError("cast Bears");
        SpellAbility spell = g.getStack().peekAbility();
        SpellAbility ability = kozilek.getSpellAbilities().stream().filter(sa -> sa.getApi() == ApiType.Counter).findFirst().orElseThrow();
        ability.setActivatingPlayer(p);
        if (!((PlayerControllerAi)p.getController()).playWithRollback(ability,sa -> sa.getTargets().add(spell))) throw new AssertionError("discard to counter");
        for (String stage : List.of("paid","resolved")) {
            if (stage.equals("resolved")) t.finishStack(g);
            System.out.printf("TRACE kozilek-counter-%s|%s|%s|%s|%d%n",stage,names(p,ZoneType.Hand),names(p,ZoneType.Graveyard),names(q,ZoneType.Graveyard),g.getStack().size());
        }
    }

    private static void fireball(CastingTrace t, int x, int targets, boolean bounce) {
        Game g=t.initAndCreateGame();
        Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
        setup(t,g,p);
        t.addCards("Mountain",8,p);
        Card bear=t.addCard("Grizzly Bears",q), giant=t.addCard("Hill Giant",q);
        Card spell=t.addCardToZone("Fireball",p,ZoneType.Hand);
        spell.getFirstSpellAbility().setXManaCostPaid(x);
        if (!t.cast(spell,p,sa -> {
            sa.setXManaCostPaid(x); sa.resetTargets();
            if (targets>=1) sa.getTargets().add(q);
            if (targets>=2) sa.getTargets().add(bear);
            if (targets>=3) sa.getTargets().add(giant);
        })) throw new AssertionError("cast Fireball");
        for (String stage : List.of("cast","resolved")) {
            if (stage.equals("resolved")) {
                if (bounce) g.getAction().moveToHand(bear,null);
                t.finishStack(g);
            }
            long tapped=p.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isTapped).count();
            System.out.printf("TRACE even-x-%d-%d-%b-%s|%d|%d|%d|%d|%d%n",x,targets,bounce,stage,tapped,q.getLife(),bear.isInPlay() ? bear.getDamage() : -1,giant.isInPlay() ? giant.getDamage() : -1,g.getStack().size());
        }
    }

    private static void ulamog(CastingTrace t,boolean bounce) {
        Game g=t.initAndCreateGame();
        Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
        setup(t,g,p);
        t.addCards("Wastes",10,p);
        Card bear=t.addCard("Grizzly Bears",q), giant=t.addCard("Hill Giant",q);
        if(!t.cast(t.addCardToZone("Ulamog, the Ceaseless Hunger",p,ZoneType.Hand),p,null)) throw new AssertionError("cast Ulamog");
        t.finishSpyAction(g);
        for (String stage : List.of("cast","resolved")) {
            if (stage.equals("resolved")) {
                if (bounce) g.getAction().moveToHand(bear,null);
                t.finishStack(g);
            }
            System.out.printf("TRACE exile-cast-%b-%s|%s|%s|%s|%d|%d%n",bounce,stage,names(q,ZoneType.Battlefield),names(q,ZoneType.Exile),names(q,ZoneType.Hand),p.getCreaturesInPlay().size(),g.getStack().size());
        }
    }

    private static void defendingLibrary(CastingTrace t, int size, boolean bounce) {
        Game g=t.initAndCreateGame();
        Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
        setup(t,g,p);
        for (int i=0;i<size;i++) t.addCardToZone(i < 20 ? "Mountain" : "Island",q,ZoneType.Library);
        Card host=t.addCard("Ulamog, the Ceaseless Hunger",p);
        g.getPhaseHandler().devModeSet(PhaseType.COMBAT_DECLARE_ATTACKERS,p);
        var combat=new forge.game.combat.Combat(p);
        g.getPhaseHandler().setCombat(combat);
        g.getTriggerHandler().resetActiveTriggers();
        combat.addAttacker(host,q);
        forge.game.combat.CombatUtil.checkDeclaredAttacker(g,host,combat,true);
        t.finishSpyAction(g);
        for (String stage: List.of("declared","resolved")) {
            if (stage.equals("resolved")) {
                if (bounce) g.getAction().moveToHand(host,null);
                t.finishStack(g);
            }
            System.out.printf("TRACE eldrazi-attack-%d-%b-%s|%s|%d|%d|%d%n",size,bounce,stage,names(q,ZoneType.Library),q.getCardsIn(ZoneType.Exile).size(),q.getLife(),g.getStack().size());
        }
    }

    private static void bringer(CastingTrace t) {
        for (String mode : List.of("five","six","healthy","cannot-lose","frozen")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1);
            Card bringer = t.addCard("Bringer of the Black Dawn", p);
            t.addCardToZone("Griselbrand",p,ZoneType.Library);
            for (int i=0; i<6; i++) t.addCardToZone("Forest",p,ZoneType.Library);
            p.setLife(switch(mode) { case "healthy","frozen" -> 20; case "six" -> 6; default -> 5; }, null);
            if (mode.equals("cannot-lose")) t.addCard("Platinum Angel",p);
            if (mode.equals("frozen")) t.addCard("Platinum Emperion",p);
            g.getPhaseHandler().devModeSet(PhaseType.UPKEEP,p);
            t.finishSpyAction(g);
            var tutor = bringer.getTriggers().stream().map(tr->tr.ensureAbility())
                    .filter(sa->sa.getApi()==ApiType.ChangeZone).findFirst().orElseThrow();
            tutor.setActivatingPlayer(p);
            boolean accepts = SpellApiToAi.Converter.get(tutor).doTrigger(p,tutor,false);
            g.getTriggerHandler().runTrigger(forge.game.trigger.TriggerType.Phase,forge.game.ability.AbilityKey.mapFromPlayer(p),false);
            t.finishSpyAction(g);
            System.out.printf("TRACE bringer-%s-before|%b|%d|%d%n", mode,accepts,p.getLife(),g.getStack().size());
            t.finishStack(g);
            System.out.printf("TRACE bringer-%s-after|%d|%s|%d%n", mode,p.getLife(),p.getCardsIn(ZoneType.Library).get(0).getName(),g.getStack().size());
        }
    }

    static void run(CastingTrace t) {
        bringer(t);
        defendingLibrary(t,23,false);
        defendingLibrary(t,5,true);
        defendingLibrary(t,0,false);
        fireball(t,5,3,false);
        fireball(t,5,3,true);
        fireball(t,1,2,false);
        fireball(t,0,0,false);
        ulamog(t,false);
        ulamog(t,true);
        tutor(t,"Vampiric Tutor",List.of("Squire"));
        tutor(t,"Worldly Tutor",List.of("Forest","Squire","Forest"));
        tutor(t,"Mystical Tutor",List.of("Island","Shock","Island"));
        tutor(t,"Enlightened Tutor",List.of("Island","Island"));
        tutor(t,"Imperial Seal",List.of());
        for (int held : List.of(0,6,7,9)) refill(t,held);
        counter(t);
    }
}
