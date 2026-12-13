package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;

final class SplitDamageTrace {
    private static void trace(String mode, String step, Game g, Player p, Player q) {
        CastingTrace.traceCreatureBoard("split-"+mode,step,g,p,q);
    }
    private static void redirect(Card host, Player p, Card from, Card to) {
        var ability = host.getSpellAbilities().stream().filter(SpellAbility::isActivatedAbility).findFirst().orElseThrow().copy();
        ability.setActivatingPlayer(p);
        if (!((PlayerControllerAi)p.getController()).playWithRollback(ability, sa -> {
            if (sa.getSubAbility() == null) sa.getTargets().add(to);
            else {sa.getTargets().add(from); sa.getSubAbility().getTargets().add(to);}
        })) throw new AssertionError(host.getName());
    }
    private static void cast(CastingTrace t, Player p, String name, Card target) {
        if (!t.cast(t.addCardToZone(name,p,ZoneType.Hand),p,sa -> sa.getTargets().add(target))) throw new AssertionError(name);
    }
    private static void ordered(CastingTrace t) {
        for (String mode : List.of("split-before-furnace","furnace-before-split","split-before-gisela","gisela-before-split")) {
            Game g=t.initAndCreateGame();
            Player p=g.getPlayers().get(1),q=g.getPlayers().get(0);
            p.setTeam(1);q.setTeam(0);p.setLife(20,null);q.setLife(20,null);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
            Card host=t.addCard("Razia, Boros Archangel",p);
            Card from=t.addCard("Darksteel Myr",p),to=t.addCard("Darksteel Myr",q);
            Card continuous=t.addCard(mode.contains("furnace")?"Furnace of Rath":"Gisela, Blade of Goldnight",p);
            t.addCard("Soulfire Grand Master",p);t.addCard("Ajani's Pridemate",p);
            t.addCards("Mountain",5,p);
            host.setSickness(false);
            redirect(host,p,from,to);t.finishStack(g);
            cast(t,p,"Alchemist's Greeting",from);
            p.runWithController(() -> t.finishStack(g),new PlayerControllerAi(g,p,p.getLobbyPlayer()) {
                @Override public forge.game.replacement.ReplacementEffect chooseSingleReplacementEffect(List<forge.game.replacement.ReplacementEffect> options) {
                    if(options.size()>1) {
                        String want = mode.startsWith("split") ? "Razia, Boros Archangel" : continuous.getName();
                        return options.stream().filter(r -> r.getHostCard().getName().startsWith(want)).findFirst().orElseThrow();
                    }
                    return super.chooseSingleReplacementEffect(options);
                }
            });
            trace(mode,"damage",g,p,q);
        }
    }
    private static void glarecaster(CastingTrace t) {
        for (String mode : List.of("all", "separate", "source-leaves", "recipient-leaves", "stifle", "unpreventable", "combat")) {
            Game g=t.initAndCreateGame();
            Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0); p.setLife(20,null); q.setLife(20,null);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
            Card host=t.addCard("Glarecaster",p);
            Card dest=t.addCard("Air Elemental",q);
            t.addCards("Plains",7,p); t.addCards("Mountain",7,p); t.addCards("Island",2,q);
            if(mode.equals("unpreventable")) t.addCard("Everlasting Torment",p);
            var ability=host.getSpellAbilities().stream().filter(SpellAbility::isActivatedAbility).findFirst().orElseThrow().copy();
            ability.setActivatingPlayer(p);
            if(!((PlayerControllerAi)p.getController()).playWithRollback(ability,sa->{
                if(mode.equals("recipient-leaves") || mode.equals("combat")) sa.getTargets().add(dest);
                else sa.getTargets().add(q);
            })) throw new AssertionError(mode);
            if(mode.equals("stifle")) {
                var top=g.getStack().peekAbility();
                if(!t.cast(t.addCardToZone("Stifle",q,ZoneType.Hand),q,sa->sa.getTargets().add(top))) throw new AssertionError(mode);
            }
            if(mode.equals("source-leaves")) cast(t,q,"Unsummon",host);
            t.finishStack(g);
            if(mode.equals("recipient-leaves")) {cast(t,q,"Unsummon",dest);t.finishStack(g);}
            trace("glare-"+mode,"ready",g,p,q);
            if(mode.equals("separate") || mode.equals("source-leaves")) {
                if(!t.cast(t.addCardToZone("Shock",p,ZoneType.Hand),p,sa->sa.getTargets().add(p)))throw new AssertionError(mode);
            } else if(mode.equals("combat")) {
                // Both creatures assign combat damage in the same damage step.
                g.getPhaseHandler().devModeSet(PhaseType.COMBAT_DECLARE_BLOCKERS,q);
                forge.game.combat.Combat combat=new forge.game.combat.Combat(q);
                combat.addAttacker(dest,p); combat.addBlocker(dest,host); combat.setBlocked(dest,true);
                g.getPhaseHandler().setCombat(combat);
                combat.orderBlockersForDamageAssignment(); combat.orderAttackersForDamageAssignment();
                g.getPhaseHandler().devModeSet(PhaseType.COMBAT_DAMAGE,q,false);
                combat.assignCombatDamage(false); combat.dealAssignedDamage();
                t.finishSpyAction(g);
            } else if(!t.cast(t.addCardToZone("Inferno",p,ZoneType.Hand),p,null)) throw new AssertionError(mode);
            t.finishStack(g);
            trace("glare-"+mode,"damage",g,p,q);
            if(mode.equals("separate")){
                cast(t,p,"Shock",host);t.finishStack(g);trace("glare-"+mode,"again",g,p,q);
            }
        }
    }
    static long benchmark(CastingTrace t) {
        Game g=t.initAndCreateGame();
        Player p=g.getPlayers().get(1),q=g.getPlayers().get(0);
        p.setTeam(1);q.setTeam(0);p.setLife(20,null);q.setLife(20,null);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN2,p);
        Card host=t.addCard("Razia, Boros Archangel",p), to=t.addCard("Air Elemental",p);
        t.addCard("Soulfire Grand Master",p);
        Card pride=t.addCard("Ajani's Pridemate",p);
        t.addCards("Mountain",3,p);host.setSickness(false);
        Card first=t.addCardToZone("Shock",p,ZoneType.Hand),second=t.addCardToZone("Shock",p,ZoneType.Hand);
        t.finishSpyAction(g);
        long start=System.nanoTime();
        redirect(host,p,host,to);t.finishStack(g);
        if(!t.cast(first,p,sa->sa.getTargets().add(host)))throw new AssertionError("first Shock");
        t.finishStack(g);
        if(!t.cast(second,p,sa->sa.getTargets().add(host)))throw new AssertionError("second Shock");
        t.finishStack(g);
        long elapsed=System.nanoTime()-start;
        if(!host.isTapped() || host.getDamage()!=1 || to.getDamage()!=3 || pride.getCounters(forge.game.card.CounterEnumType.P1P1)!=2
                || p.getLife()!=24 || p.getCardsIn(ZoneType.Graveyard).size()!=2 || !g.getStack().isEmpty())throw new AssertionError("unexpected redirection benchmark state");
        return elapsed;
    }
    static void run(CastingTrace t) {
        for (String mode : List.of("en-kor", "several", "self", "stifle", "expires", "source-leaves", "recipient-leaves", "razia", "opponent", "razia-leaves", "protected-leaves", "successive", "torment", "chain", "paid")) {
            Game g=t.initAndCreateGame();
            Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0); p.setLife(20,null); q.setLife(20,null);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
            boolean razia=List.of("razia","opponent","razia-leaves","protected-leaves","successive","torment","chain").contains(mode);
            Card host=t.addCard(razia?"Razia, Boros Archangel":mode.equals("paid")?"Zealous Inquisitor":"Spirit en-Kor",p);
            Card bear=t.addCard("Runeclaw Bear",p);
            Card to=t.addCard(mode.equals("chain")?"Spirit en-Kor":"Air Elemental",mode.equals("opponent") || mode.equals("paid")?q:p);
            if (mode.equals("self")) to=host;
            Card from=List.of("razia-leaves","protected-leaves").contains(mode)?bear:host;
            t.addCard("Soulfire Grand Master",p);
            t.addCard("Ajani's Pridemate",p);
            if (mode.equals("torment")) t.addCard("Everlasting Torment",q);
            t.addCards("Mountain",5,p); t.addCards("Plains",2,p); t.addCards("Island",2,q);
            host.setSickness(false);
            if(mode.equals("chain")) redirect(to,p,to,bear);
            redirect(host,p,from,to);
            if(mode.equals("several")) redirect(host,p,from,to);
            trace(mode,"stack",g,p,q);
            switch (mode) {
                case "stifle" -> {
                    var ability=g.getStack().peekAbility();
                    if(!t.cast(t.addCardToZone("Stifle",q,ZoneType.Hand),q,sa->sa.getTargets().add(ability))) throw new AssertionError(mode);
                }
                case "source-leaves", "razia-leaves" -> cast(t,q,"Unsummon",host);
                case "recipient-leaves" -> cast(t,q,"Unsummon",to);
            }
            t.finishStack(g);
            if(mode.equals("protected-leaves")) {cast(t,q,"Unsummon",from); t.finishStack(g);}
            if(mode.equals("expires")) {g.getEndOfTurn().executeUntil();g.getCleanup().executeUntil();t.finishSpyAction(g);}
            trace(mode,"ready",g,p,q);
            Card damageTarget=from.isInPlay()?from:bear.isInPlay()?bear:host;
            cast(t,p, List.of("razia","opponent","torment","chain").contains(mode)?"Alchemist's Greeting":"Shock",damageTarget);
            t.finishStack(g);
            trace(mode,"damage",g,p,q);
            if(mode.equals("successive")) {cast(t,p,"Shock",host); t.finishStack(g);trace(mode,"again",g,p,q);}
        }
        glarecaster(t);
        ordered(t);
    }
}
