package forge.ai;

import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.combat.Combat;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.trigger.WrappedAbility;
import forge.game.zone.ZoneType;
import java.util.List;

final class CombatExitTrace {
    private static void advance(CastingTrace t, Game game, PhaseType phase) {
        if (!game.getPhaseHandler().devAdvanceToPhase(phase, () -> t.finishStack(game)))
            throw new AssertionError(phase);
        t.finishSpyAction(game);
    }

    private static void state(String mode, String step, Game game, Card attacker, Card blocker, Player defender) {
        System.out.printf("TRACE exit-combat-%s-%s|%b|%b|%b|%d|%d|%d|%d|%d%n",
                mode, step, attacker.getView().isAttacking(), blocker.getView().isBlocking(),
                attacker.isTapped(), attacker.getCounters(CounterEnumType.STUN),
                attacker.getDamage(), blocker.getDamage(), defender.getLife(), game.getStack().size());
    }

    private static PlayerControllerAi aiming(Game game, Player who, String host, Card target) {
        return new PlayerControllerAi(game, who, who.getLobbyPlayer()) {
            @Override public void orderAndPlaySimultaneousSa(List<SpellAbility> abilities) {
                for (SpellAbility ability : abilities) {
                    if (ability.getHostCard().getName().equals(host) && ability.usesTargeting()) {
                        if (ability.canTarget(target)) {
                            ability.resetTargets();
                            ability.getTargets().add(target);
                            ComputerUtil.playStack(ability, who, game);
                        }
                    } else super.orderAndPlaySimultaneousSa(List.of(ability));
                }
            }
        };
    }

    private static void targeted(CastingTrace t) {
        for (String mode : List.of("cavalier-tap", "cavalier-decline", "spirit-attacker", "spirit-blocker",
                "spirit-main", "spirit-stifled", "spirit-fizzle", "spirit-unopposed")) {
            Game game = t.initAndCreateGame();
            Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            p.setLife(20,null); q.setLife(20,null);
            boolean cavalier = mode.startsWith("cavalier");
            Card attacker = t.addCard(cavalier ? "Gustcloak Cavalier" : "Hill Giant", p);
            attacker.setSickness(false);
            Card blocker = t.addCard("Sporecap Spider", q);
            Card recon = t.addCard("Reconnaissance", p);
            t.addCards("Plains", 4, q); t.addCards("Island", 2, q);
            t.fillLibrary(p, 3); t.fillLibrary(q, 3);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
            t.finishSpyAction(game);
            if (!mode.equals("spirit-main")) {
                p.runWithController(() -> advance(t, game, PhaseType.COMBAT_DECLARE_ATTACKERS), new PlayerControllerAi(game, p, p.getLobbyPlayer()) {
                    @Override public void declareAttackers(Player who, Combat combat) { combat.addAttacker(attacker, q); }
                    @Override public void orderAndPlaySimultaneousSa(List<SpellAbility> list) {
                        aiming(game, p, "Gustcloak Cavalier", blocker).orderAndPlaySimultaneousSa(list);
                    }
                });
                if (cavalier) {
                    state(mode, "pending", game, attacker, blocker, q);
                    p.runWithController(() -> t.finishStack(game), new PlayerControllerAi(game, p, p.getLobbyPlayer()) {
                        @Override public boolean confirmTrigger(WrappedAbility a) { return mode.equals("cavalier-tap"); }
                    });
                    System.out.printf("TRACE exit-combat-%s-tap|%b|%d%n", mode, blocker.isTapped(), game.getStack().size());
                } else t.finishStack(game);
                q.runWithController(() -> advance(t, game, PhaseType.COMBAT_DECLARE_BLOCKERS), new PlayerControllerAi(game, q, q.getLobbyPlayer()) {
                    @Override public void declareBlockers(Player who, Combat combat) {
                        if (!blocker.isTapped() && !mode.equals("spirit-unopposed")) combat.addBlocker(attacker, blocker);
                    }
                });
                state(mode, "blocked", game, attacker, blocker, q);
            }
            if (!cavalier) {
                Card target = mode.equals("spirit-blocker") ? blocker : attacker;
                Card spirit = t.addCardToZone("Hollowhenge Spirit", q, ZoneType.Hand);
                if (!t.cast(spirit, q, null)) throw new AssertionError(mode);
                q.runWithController(() -> { game.getStack().resolveStack(); t.finishSpyAction(game); }, aiming(game, q, "Hollowhenge Spirit", target));
                state(mode, "pending", game, attacker, blocker, q);
                if (mode.equals("spirit-stifled")) {
                    SpellAbility sa = game.getStack().iterator().next().getSpellAbility();
                    if (!t.cast(t.addCardToZone("Stifle", q, ZoneType.Hand), q, a -> a.getTargets().add(sa))) throw new AssertionError(mode);
                }
                if (mode.equals("spirit-fizzle")) {
                    SpellAbility sa = recon.getSpellAbilities().stream().filter(a -> a.getApi() == ApiType.RemoveFromCombat).findFirst().orElseThrow().copy();
                    sa.setActivatingPlayer(p);
                    if (!((PlayerControllerAi)p.getController()).playWithRollback(sa, a -> a.getTargets().add(attacker))) throw new AssertionError(mode);
                }
            }
            if (cavalier) p.runWithController(() -> t.finishStack(game), new PlayerControllerAi(game, p, p.getLobbyPlayer()) {
                @Override public boolean confirmTrigger(WrappedAbility ability) { return true; }
            }); else t.finishStack(game);
            state(mode, "resolved", game, attacker, blocker, q);
            if (!mode.equals("spirit-main")) {
                advance(t, game, PhaseType.COMBAT_DAMAGE);
                state(mode, "damage", game, attacker, blocker, q);
            }
        }
    }

    private static void defendingDraw(CastingTrace t) {
        for (String mode : List.of("pay", "decline", "auto", "empty", "limit", "stun", "stifle", "return", "return-auto")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            p.setLife(20,null); q.setLife(20,null);
            Card heavy = t.addCard("Shakedown Heavy", p);
            heavy.setSickness(false);
            if (!mode.equals("empty")) for (int i=0; i<3; i++) t.addCardToZone("Plains", p, ZoneType.Library);
            t.addCards("Island",2,q); t.fillLibrary(q,3);
            if (mode.equals("limit")) { t.addCard("Spirit of the Labyrinth",p); p.drawCard(); }
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
            t.finishSpyAction(g);
            p.runWithController(() -> advance(t,g,PhaseType.COMBAT_DECLARE_ATTACKERS), new PlayerControllerAi(g,p,p.getLobbyPlayer()) {
                @Override public void declareAttackers(Player who, Combat combat) { combat.addAttacker(heavy,q); }
            });
            if (mode.equals("stun")) heavy.addCounterInternal(CounterEnumType.STUN,1,p,false,null,null);
            if (mode.equals("stifle") || mode.startsWith("return")) {
                SpellAbility trigger = g.getStack().iterator().next().getSpellAbility();
                Card response = t.addCardToZone(mode.equals("stifle") ? "Stifle" : "Unsummon",q,ZoneType.Hand);
                if (!t.cast(response,q,a -> {
                    if (mode.equals("stifle")) a.getTargets().add(trigger); else a.getTargets().add(heavy);
                })) throw new AssertionError(mode);
                g.getStack().resolveStack(); t.finishSpyAction(g);
            }
            if (mode.equals("auto") || mode.equals("return-auto")) t.finishStack(g);
            else q.runWithController(() -> t.finishStack(g), new PlayerControllerAi(g,q,q.getLobbyPlayer()) {
                @Override public boolean payCostToPreventEffect(forge.game.cost.Cost cost, SpellAbility sa, boolean alreadyPaid, forge.util.collect.FCollectionView<Player> payers) {
                    if (mode.equals("decline") || !ComputerUtilCost.canPayCost(cost,sa,q,true)) return false;
                    return new forge.game.cost.CostPayment(cost,sa).payComputerCosts(new AiCostDecision(q,sa,true));
                }
            });
            Card current = g.findById(heavy.getId());
            System.out.printf("TRACE exit-draw-%s|%b|%b|%d|%d|%d|%b%n",mode,
                    current != null && current.isInZone(ZoneType.Battlefield) && current.getView().isAttacking(),
                    current != null && current.isTapped(), current == null ? 0 : current.getCounters(CounterEnumType.STUN),p.getCardsIn(ZoneType.Hand).size(),
                    p.getCardsIn(ZoneType.Library).size(),g.isGameOver());
        }
    }

    static void run(CastingTrace t) {
        for (String mode : List.of("lab-attacker", "lab-blocker", "trample", "recon", "stun", "stifled",
                "twice", "after-damage", "self", "savior", "decline", "counter-trigger",
                "two-sources", "two-blockers", "unblocked", "auto", "savior-vigilance")) {
            Game game = t.initAndCreateGame();
            Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            p.setLife(20, null); q.setLife(20, null);
            boolean lab = mode.startsWith("lab-") || mode.equals("trample");
            boolean trigger = switch (mode) {
                case "self", "savior", "decline", "counter-trigger", "two-sources", "two-blockers",
                     "unblocked", "auto", "savior-vigilance" -> true;
                default -> false;
            };
            String creature = switch (mode) {
                case "trample" -> "Stampeding Rhino";
                case "savior-vigilance" -> "Serra Angel";
                case "self", "decline", "counter-trigger", "two-sources", "two-blockers",
                     "unblocked", "auto" -> "Gustcloak Sentinel";
                default -> "Hill Giant";
            };
            Card attacker = t.addCard(creature, p);
            attacker.setSickness(false);
            Card blocker = t.addCard(mode.equals("savior-vigilance") ? "Sporecap Spider" : "Giant Spider", q);
            Card second = mode.equals("two-blockers") ? t.addCard("Wall of Wood", q) : null;
            boolean savior = mode.equals("savior") || mode.equals("savior-vigilance") || mode.equals("two-sources");
            Card source = savior ? t.addCard("Gustcloak Savior", p)
                    : trigger ? attacker : t.addCard(lab ? "Labyrinth of Skophos" : "Reconnaissance", lab ? q : p);
            t.addCards("Island", 5, q);
            for (Player who : List.of(p,q))
                for (int i = 0; i < 3; i++) t.addCardToZone("Plains", who, ZoneType.Library);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
            t.finishSpyAction(game);
            p.runWithController(() -> advance(t, game, PhaseType.COMBAT_DECLARE_ATTACKERS), new PlayerControllerAi(game, p, p.getLobbyPlayer()) {
                @Override public void declareAttackers(Player who, Combat combat) { combat.addAttacker(attacker, q); }
            });
            t.finishStack(game);
            if (mode.equals("stun")) attacker.addCounterInternal(CounterEnumType.STUN, 1, p, false, null, null);
            q.runWithController(() -> advance(t, game, PhaseType.COMBAT_DECLARE_BLOCKERS), new PlayerControllerAi(game, q, q.getLobbyPlayer()) {
                @Override public void declareBlockers(Player who, Combat combat) {
                    if (!mode.equals("unblocked")) combat.addBlocker(attacker, blocker);
                    if (second != null) combat.addBlocker(attacker, second);
                }
            });
            state(mode, "blocked", game, attacker, blocker, q);
            if (mode.equals("after-damage")) advance(t, game, PhaseType.COMBAT_DAMAGE);
            if (!trigger) {
                Player who = lab ? q : p;
                Card target = mode.equals("lab-blocker") || mode.equals("trample") ? blocker : attacker;
                int attempts = mode.equals("twice") ? 2 : 1;
                for (int i = 0; i < attempts; i++) {
                    SpellAbility sa = source.getSpellAbilities().stream().filter(a -> a.getApi() == ApiType.RemoveFromCombat).findFirst().orElseThrow().copy();
                    sa.setActivatingPlayer(who);
                    if (!((PlayerControllerAi) who.getController()).playWithRollback(sa, a -> a.getTargets().add(target))) throw new AssertionError(mode);
                    t.finishSpyAction(game);
                }
            }
            if (mode.equals("counter-trigger") || mode.equals("stifled")) {
                SpellAbility sa = game.getStack().iterator().next().getSpellAbility();
                if (!t.cast(t.addCardToZone("Stifle", q, ZoneType.Hand), q, a -> a.getTargets().add(sa))) throw new AssertionError(mode);
            }
            state(mode, "pending", game, attacker, blocker, q);
            if (mode.equals("auto") || mode.equals("savior-vigilance")) t.finishStack(game);
            else p.runWithController(() -> t.finishStack(game), new PlayerControllerAi(game, p, p.getLobbyPlayer()) {
                @Override public boolean confirmTrigger(WrappedAbility ability) { return !mode.equals("decline"); }
            });
            state(mode, "resolved", game, attacker, blocker, q);
            if (!mode.equals("after-damage")) advance(t, game, PhaseType.COMBAT_DAMAGE);
            state(mode, "damage", game, attacker, blocker, q);
            advance(t, game, PhaseType.MAIN2);
            state(mode, "main", game, attacker, blocker, q);
        }
        targeted(t);
        defendingDraw(t);
    }
}
