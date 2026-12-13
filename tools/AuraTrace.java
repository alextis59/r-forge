package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.combat.Combat;
import forge.game.keyword.Keyword;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.replacement.ReplacementEffect;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;
import java.util.stream.Collectors;

final class AuraTrace {
    private static String state(Player p) {
        String creatures = p.getCreaturesInPlay().stream().map(c -> c.getName()+"/"+c.getNetPower()+"/"+c.getNetToughness()
            +"/"+c.getAmountOfKeyword(Keyword.LIFELINK)+"/"+c.getAmountOfKeyword(Keyword.INDESTRUCTIBLE)
            +"/"+c.getDamage()+"/"+c.getCounters(CounterEnumType.P1P1)).sorted().collect(Collectors.joining(","));
        String grave = p.getCardsIn(ZoneType.Graveyard).stream().map(Card::getName).sorted().collect(Collectors.joining(","));
        return p.getLife()+"|"+creatures+"|"+grave;
    }

    static void run(CastingTrace t) {
        for (String mode : List.of("lifelink","double-link","spirit","enemy-spirit","enemy-lifelink","both",
            "aura-gone","host-gone","aura-then-host","host-with-spirit","stifle","gift","weight","ignition","linked-ignition","fizzle",
            "furnace-ignition","stacked-ignition","opposing-triple-ignition","shield-ignition","furnace-first-shield-ignition")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0); p.setLife(20,null); q.setLife(20,null);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
            boolean ignition = mode.endsWith("ignition") || mode.equals("fizzle");
            Player controller = mode.startsWith("enemy-") ? q : p;
            Player victim = controller == p ? q : p;
            Card host = t.addCard(ignition || mode.equals("gift") || mode.equals("weight") ? "Runeclaw Bear" : "Prodigal Sorcerer",controller);
            host.setSickness(false);
            Card pride = t.addCard("Ajani's Pridemate",p);
            t.addCards("Plains",7,p); t.addCards("Mountain",5,p); t.addCard("Swamp",p);
            if (ignition) {
                if (!t.cast(t.addCardToZone("Indestructibility",p,ZoneType.Hand),p,sa -> sa.getTargets().add(pride))) throw new AssertionError(mode);
                t.finishStack(g);
                t.addCard("Grizzly Bears",q);
                t.addCard("Wall of Air",q);
                if (List.of("furnace-ignition","stacked-ignition","shield-ignition","furnace-first-shield-ignition").contains(mode)) t.addCard("Furnace of Rath",q);
                if (mode.equals("stacked-ignition")) t.addCard("Fiery Emancipation",p);
                if (mode.equals("opposing-triple-ignition")) t.addCard("City on Fire",q);
                if (mode.endsWith("shield-ignition")) {
                    Card healer = t.addCard("Samite Healer",q);
                    healer.setSickness(false);
                    SpellAbility shield = healer.getSpellAbilities().stream().filter(SpellAbility::isActivatedAbility).findFirst().orElseThrow();
                    shield.setActivatingPlayer(q);
                    if (!((PlayerControllerAi)q.getController()).playWithRollback(shield,sa -> sa.getTargets().add(q))) throw new AssertionError(mode);
                    t.finishStack(g);
                }
            }
            String name = mode.contains("spirit") || mode.equals("stifle") ? "Spirit Link"
                : mode.equals("gift") ? "Gift of Orzhova" : mode.equals("weight") ? "Dead Weight" : "Lifelink";
            if (!t.cast(t.addCardToZone(name,p,ZoneType.Hand),p,sa -> sa.getTargets().add(host))) throw new AssertionError(mode);
            t.finishStack(g);
            if (List.of("double-link","both","linked-ignition").contains(mode)) {
                String second = mode.equals("double-link") ? "Lifelink" : "Spirit Link";
                if (!t.cast(t.addCardToZone(second,p,ZoneType.Hand),p,sa -> sa.getTargets().add(host))) throw new AssertionError(mode);
                t.finishStack(g);
            }
            for (String step : List.of("attached","damage","settled")) {
                if (step.equals("damage") && !mode.equals("weight")) {
                    if (mode.equals("gift")) {
                        g.getPhaseHandler().devModeSet(PhaseType.COMBAT_DECLARE_ATTACKERS,p);
                        Combat combat = new Combat(p); g.getPhaseHandler().setCombat(combat);
                        combat.addAttacker(host,q); host.setTapped(true); combat.setBlocked(host,false);
                        g.getPhaseHandler().devModeSet(PhaseType.COMBAT_DAMAGE,p,false);
                        combat.assignCombatDamage(false); combat.dealAssignedDamage();
                    } else {
                        if (ignition) {
                            if (!t.cast(t.addCardToZone("Chandra's Ignition",p,ZoneType.Hand),p,sa -> sa.getTargets().add(host))) throw new AssertionError(mode);
                        } else {
                            SpellAbility ping = host.getSpellAbilities().stream().filter(sa -> sa.isActivatedAbility()).findFirst().orElseThrow();
                            ping.setActivatingPlayer(controller);
                            if (!((PlayerControllerAi)controller.getController()).playWithRollback(ping,sa -> sa.getTargets().add(victim))) throw new AssertionError(mode);
                        }
                        if (mode.equals("aura-gone") || mode.equals("aura-then-host")) {
                            Card aura = p.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.getName().equals("Lifelink")).findFirst().orElseThrow();
                            t.addCards("Plains",2,q);
                            if (!t.cast(t.addCardToZone("Disenchant",q,ZoneType.Hand),q,sa -> sa.getTargets().add(aura))) throw new AssertionError(mode);
                            g.getStack().resolveStack();
                            t.finishSpyAction(g);
                        }
                        if (List.of("host-gone","aura-then-host","host-with-spirit","fizzle").contains(mode)) {
                            t.addCard("Island",q);
                            if (!t.cast(t.addCardToZone("Unsummon",q,ZoneType.Hand),q,sa -> sa.getTargets().add(host))) throw new AssertionError(mode);
                            g.getStack().resolveStack();
                            t.finishSpyAction(g);
                        }
                        if (mode.endsWith("shield-ignition")) {
                            // The affected player chooses which of the two legal replacements applies first.
                            q.runWithController(() -> g.getStack().resolveStack(), new PlayerControllerAi(g,q,q.getLobbyPlayer()) {
                                @Override public ReplacementEffect chooseSingleReplacementEffect(List<ReplacementEffect> options) {
                                    if (options.size()>1 && options.stream().anyMatch(r -> r.getHostCard().getName().equals("Furnace of Rath"))) {
                                        return options.stream().filter(r -> r.getHostCard().getName().equals("Furnace of Rath")==mode.startsWith("furnace-first")).findFirst().orElseThrow();
                                    }
                                    return super.chooseSingleReplacementEffect(options);
                                }
                            });
                        } else g.getStack().resolveStack();
                    }
                    t.finishSpyAction(g);
                }
                if (step.equals("settled")) {
                    if (mode.equals("stifle")) {
                        t.addCard("Island",q);
                        SpellAbility trigger = g.getStack().peekAbility();
                        if (!t.cast(t.addCardToZone("Stifle",q,ZoneType.Hand),q,sa -> sa.getTargets().add(trigger))) throw new AssertionError(mode);
                    }
                    t.finishStack(g);
                }
                System.out.println("TRACE aura-"+mode+"-"+step+"|"+state(p)+"|"+state(q)+"|"+g.getStack().size());
            }
        }
    }
}
