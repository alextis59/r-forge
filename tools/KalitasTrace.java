package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;
import java.util.stream.Collectors;

final class KalitasTrace {
    private static String zone(Player p, ZoneType z) {
        return p.getCardsIn(z).stream().map(Card::getName).sorted().collect(Collectors.joining(","));
    }
    private static String state(Player p) {
        String creatures=p.getCreaturesInPlay().stream().map(c -> c.getName()+"/"+c.getNetPower()+"/"+c.getNetToughness()+"/"+c.getDamage()+"/"+c.getCounters(CounterEnumType.P1P1)).sorted().collect(Collectors.joining(","));
        return creatures+"|"+zone(p,ZoneType.Graveyard)+"|"+zone(p,ZoneType.Exile);
    }
    private static void cast(CastingTrace t,Player p,String name,Card target) {
        Card c=t.addCardToZone(name,p,ZoneType.Hand);
        if (!t.cast(c,p,target==null ? null : sa -> sa.getTargets().add(target))) throw new AssertionError(name);
    }
    private static void cumulative(CastingTrace t) {
        for (String mode : List.of("Aboroth","Doubling Season","Solemnity","Gallowbraid","Illusionary Forces","Stifle")) {
            Game g=t.initAndCreateGame();
            Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0); p.setLife(20,null); q.setLife(20,null);
            String name=List.of("Doubling Season","Solemnity","Stifle").contains(mode)?"Aboroth":mode;
            Card body=t.addCard(name,p);
            if (mode.equals("Doubling Season") || mode.equals("Solemnity")) t.addCard(mode,p);
            if (mode.equals("Illusionary Forces")) t.addCard("Island",p);
            if (mode.equals("Stifle")) t.addCard("Island",q);
            for (int turn=0;turn<3;turn++) {
                for (Card land : p.getLandsInPlay()) land.setTapped(false);
                g.getPhaseHandler().devModeSet(PhaseType.UPKEEP,p,turn*2+1);
                g.getTriggerHandler().resetActiveTriggers();
                g.getTriggerHandler().runTrigger(forge.game.trigger.TriggerType.Phase,forge.game.ability.AbilityKey.mapFromPlayer(p),false);
                t.finishSpyAction(g);
                if (turn==0 && mode.equals("Stifle")) {
                    SpellAbility trigger=g.getStack().peekAbility();
                    if (!t.cast(t.addCardToZone("Stifle",q,ZoneType.Hand),q,sa -> sa.getTargets().add(trigger))) throw new AssertionError(mode);
                }
                t.finishStack(g);
                System.out.println("TRACE cumulative-"+mode+"-"+turn+"|"+(body.isInPlay()?body.getCounters(CounterEnumType.AGE)+"/"+body.getCounters(CounterEnumType.M1M1):"gone")+"|"+p.getLife()+"|"+zone(p,ZoneType.Graveyard));
            }
        }
    }

    private static void gravecrawler(CastingTrace t) {
        for (String mode : List.of("no-zombie","own","removed","foreign-zombie","foreign-owner-zombie","foreign-both","foreign-neither")) {
            Game g=t.initAndCreateGame();
            Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p,3);
            boolean foreign=mode.startsWith("foreign");
            Card zombie=null;
            if (List.of("own","removed","foreign-zombie","foreign-both").contains(mode)) zombie=t.addCard("Walking Corpse",p);
            if (List.of("foreign-owner-zombie","foreign-both").contains(mode)) t.addCard("Walking Corpse",q);
            t.addCards("Swamp",3,p); t.addCard("Mountain",p); t.addCard("Island",p);
            Card crawler=t.addCardToZone("Gravecrawler",foreign?q:p,ZoneType.Graveyard);
            if (foreign) {cast(t,p,"Shaman's Trance",null); t.finishStack(g);}
            if (mode.equals("removed")) {cast(t,p,"Unsummon",zombie);t.finishStack(g);}
            t.finishSpyAction(g);
            var play=crawler.getAllPossibleAbilities(p,false).stream().filter(sa -> {
                sa.setActivatingPlayer(p);
                return sa.isSpell() && sa.canPlay();
            }).findFirst();
            boolean played=play.isPresent() && ((PlayerControllerAi)p.getController()).playWithRollback(play.get(),null);
            t.finishStack(g);
            System.out.println("TRACE gravecrawler-"+mode+"|"+played+"|"+state(p)+"|"+state(q));
        }
    }
    private static void damage(CastingTrace t) {
        for (String mode : List.of("gisela-protect","gisela-double","redirect","banefire","shield-first","redirect-first","halve-first","double-first")) {
            Game g=t.initAndCreateGame();
            Player p=g.getPlayers().get(1),q=g.getPlayers().get(0);
            p.setTeam(1);q.setTeam(0);p.setLife(20,null);q.setLife(20,null);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
            t.addCards("Mountain",6,p);
            if (mode.equals("gisela-double")) t.addCard("Gisela, Blade of Goldnight",p);
            if (List.of("gisela-protect","banefire","halve-first","double-first").contains(mode)) t.addCard("Gisela, Blade of Goldnight",q);
            if (List.of("redirect","banefire","shield-first","redirect-first").contains(mode)) t.addCard("Palisade Giant",q);
            if (mode.equals("halve-first") || mode.equals("double-first")) t.addCard("Furnace of Rath",p);
            if (mode.equals("shield-first") || mode.equals("redirect-first")) {
                Card healer=t.addCard("Samite Healer",q);
                healer.setSickness(false);
                var shield=healer.getSpellAbilities().stream().filter(SpellAbility::isActivatedAbility).findFirst().orElseThrow();
                shield.setActivatingPlayer(q);
                if (!((PlayerControllerAi)q.getController()).playWithRollback(shield,sa -> sa.getTargets().add(q))) throw new AssertionError(mode);
                t.finishStack(g);
            }
            var bolt=t.addCardToZone(mode.equals("banefire")?"Banefire":"Lightning Bolt",p,ZoneType.Hand).getFirstSpellAbility();
            bolt.setActivatingPlayer(p);
            if (mode.equals("banefire")) bolt.setXManaCostPaid(5);
            if (!((PlayerControllerAi)p.getController()).playWithRollback(bolt,sa -> sa.getTargets().add(q))) throw new AssertionError(mode);
            q.runWithController(() -> t.finishStack(g),new PlayerControllerAi(g,q,q.getLobbyPlayer()) {
                @Override public forge.game.replacement.ReplacementEffect chooseSingleReplacementEffect(List<forge.game.replacement.ReplacementEffect> options) {
                    if (mode.endsWith("-first") && options.size()>1) {
                        String host=switch(mode) {case "halve-first" -> "Gisela, Blade of Goldnight";case "double-first" -> "Furnace of Rath";default -> "Palisade Giant";};
                        return options.stream().filter(r -> r.getHostCard().getName().equals(host)!=mode.equals("shield-first")).findFirst().orElseThrow();
                    }
                    return super.chooseSingleReplacementEffect(options);
                }
            });
            System.out.println("TRACE ordered-damage-"+mode+"|"+p.getLife()+"|"+q.getLife()+"|"+state(p)+"|"+state(q));
        }
    }

    static void run(CastingTrace t) {
        for (String mode : List.of("wrath","mirror","lethal","tokens","undying","grow","stifle","push","revolt-response","over-limit")) {
            Game g=t.initAndCreateGame();
            Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0); p.setLife(20,null); q.setLife(20,null);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
            Card kalitas=t.addCard("Kalitas, Traitor of Ghet",p);
            Card ally=t.addCard("Grizzly Bears",p);
            String enemy=mode.equals("undying") ? "Young Wolf" : mode.equals("over-limit") ? "Air Elemental" : List.of("push","revolt-response").contains(mode) ? "Hill Giant" : "Runeclaw Bear";
            Card victim=t.addCard(enemy,q);
            t.addCards("Plains",4,p); t.addCards("Swamp",4,p); t.addCards("Mountain",4,p); t.addCard("Island",p);
            t.addCards("Plains",2,q); t.addCard("Island",q);
            if (mode.equals("mirror")) t.addCard("Kalitas, Traitor of Ghet",q);
            if (mode.equals("wrath")) t.addCard("Aboroth",q);
            if (mode.equals("tokens")) {cast(t,q,"Raise the Alarm",null); t.finishStack(g);}
            if (mode.equals("lethal")) {cast(t,p,"Lightning Bolt",kalitas); t.finishStack(g);}
            if (mode.equals("grow") || mode.equals("stifle")) {cast(t,p,"Fatal Push",victim); t.finishStack(g);}
            for (String step : List.of("ready","cast","done")) {
                if (step.equals("cast")) {
                    if (mode.equals("grow") || mode.equals("stifle")) {
                        SpellAbility ability=kalitas.getSpellAbilities().stream().filter(SpellAbility::isActivatedAbility).findFirst().orElseThrow();
                        ability.setActivatingPlayer(p);
                        if (!((PlayerControllerAi)p.getController()).playWithRollback(ability,null)) throw new AssertionError(mode);
                    } else if (List.of("wrath","mirror","tokens").contains(mode)) cast(t,p,"Wrath of God",null);
                    else if (mode.equals("lethal")) cast(t,p,"Pyroclasm",null);
                    else if (mode.equals("undying")) cast(t,p,"Electrify",victim);
                    else cast(t,p,"Fatal Push",victim);
                }
                if (step.equals("done")) {
                    if (mode.equals("revolt-response") || mode.equals("over-limit")) cast(t,p,"Unsummon",ally);
                    if (mode.equals("stifle")) {
                        SpellAbility ability=g.getStack().peekAbility();
                        if (!t.cast(t.addCardToZone("Stifle",q,ZoneType.Hand),q,sa -> sa.getTargets().add(ability))) throw new AssertionError(mode);
                    }
                    t.finishStack(g);
                }
                System.out.println("TRACE kalitas-"+mode+"-"+step+"|"+state(p)+"|"+state(q)+"|"+g.getStack().size());
            }
        }
        cumulative(t);
        gravecrawler(t);
        damage(t);
    }
}
