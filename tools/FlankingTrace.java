package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.combat.Combat;
import forge.game.keyword.Keyword;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;

import java.util.ArrayList;
import java.util.List;
import java.util.stream.Collectors;

final class FlankingTrace {
    private static String board(Player player) {
        String creatures =
                player.getCreaturesInPlay().stream()
                        .map(
                                c ->
                                        c.getName()
                                                + "/"
                                                + c.getNetPower()
                                                + "/"
                                                + c.getNetToughness()
                                                + "/"
                                                + c.getAmountOfKeyword(Keyword.FLANKING)
                                                + "/"
                                                + c.getAmountOfKeyword(Keyword.EXALTED)
                                                + "/"
                                                + c.getDamage())
                        .sorted()
                        .collect(Collectors.joining(","));
        String grave =
                player.getCardsIn(ZoneType.Graveyard).stream()
                        .map(Card::getName)
                        .sorted()
                        .collect(Collectors.joining(","));
        return player.getLife() + "|" + creatures + "|" + grave;
    }

    private static void trace(String mode, String step, Game game, Player p, Player q) {
        System.out.println(
                "TRACE "
                        + mode
                        + "-"
                        + step
                        + "|"
                        + board(p)
                        + "|"
                        + board(q)
                        + "|"
                        + game.getStack().size());
    }

    private static void advance(CastingTrace t, Game g, PhaseType phase) {
        if (!g.getPhaseHandler().devAdvanceToPhase(phase, () -> t.finishStack(g)))
            throw new AssertionError(phase);
        t.finishSpyAction(g);
    }

    static void run(CastingTrace t) {
        for (String mode :
                List.of(
                        "single",
                        "two-grants",
                        "two-blockers",
                        "flanking-blocker",
                        "other-controller",
                        "master",
                        "stifle",
                        "bounce-grant",
                        "exalted",
                        "attacking-together",
                        "aura",
                        "trample-grant")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1);
            q.setTeam(0);
            p.setLife(20, null);
            q.setLife(20, null);
            Card attacker =
                    t.addCard(
                            mode.equals("aura")
                                    ? "Grizzly Bears"
                                    : mode.equals("trample-grant")
                                            ? "Hill Giant"
                                            : "Sidewinder Sliver",
                            p);
            attacker.setSickness(false);
            Card partner =
                    t.addCard(
                            switch (mode) {
                                case "two-grants", "stifle", "bounce-grant" -> "Sidewinder Sliver";
                                case "master" -> "Cavalry Master";
                                case "trample-grant" -> "Surrak Dragonclaw";
                                case "attacking-together", "exalted" -> "Sublime Archangel";
                                default -> "Grizzly Bears";
                            },
                            p);
            partner.setSickness(false);
            if (mode.equals("exalted") || mode.equals("attacking-together"))
                t.addCard("Cathedral of War", p);
            List<Card> blockers = new ArrayList<>();
            blockers.add(
                    t.addCard(
                            switch (mode) {
                                case "flanking-blocker" -> "Benalish Cavalry";
                                case "trample-grant" -> "Grizzly Bears";
                                case "other-controller" -> "Sidewinder Sliver";
                                default -> "Hill Giant";
                            },
                            q));
            if (mode.equals("two-blockers")) blockers.add(t.addCard("Centaur Courser", q));
            t.addCard("Island", q);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
            if (mode.equals("aura")) {
                t.addCards("Mountain", 2, p);
                if (!t.cast(
                        t.addCardToZone("Agility", p, ZoneType.Hand),
                        p,
                        sa -> sa.getTargets().add(attacker))) throw new AssertionError(mode);
                t.finishStack(g);
            }
            t.finishSpyAction(g);
            trace(mode, "ready", g, p, q);
            p.runWithController(
                    () -> advance(t, g, PhaseType.COMBAT_DECLARE_ATTACKERS),
                    new PlayerControllerAi(g, p, p.getLobbyPlayer()) {
                        @Override
                        public void declareAttackers(Player who, Combat combat) {
                            combat.addAttacker(attacker, q);
                            if (mode.equals("attacking-together")) combat.addAttacker(partner, q);
                        }
                    });
            trace(mode, "attack", g, p, q);
            t.finishStack(g);
            q.runWithController(
                    () -> advance(t, g, PhaseType.COMBAT_DECLARE_BLOCKERS),
                    new PlayerControllerAi(g, q, q.getLobbyPlayer()) {
                        @Override
                        public void declareBlockers(Player who, Combat combat) {
                            for (Card b : blockers) combat.addBlocker(attacker, b);
                        }
                    });
            trace(mode, "blocked", g, p, q);
            if (mode.equals("stifle")) {
                SpellAbility trigger = g.getStack().iterator().next().getSpellAbility();
                if (!t.cast(
                        t.addCardToZone("Stifle", q, ZoneType.Hand),
                        q,
                        sa -> sa.getTargets().add(trigger))) throw new AssertionError(mode);
            }
            if (mode.equals("bounce-grant")
                    && !t.cast(
                            t.addCardToZone("Unsummon", q, ZoneType.Hand),
                            q,
                            sa -> sa.getTargets().add(partner))) throw new AssertionError(mode);
            if (!g.getStack().isEmpty()) {
                g.getStack().resolveStack();
                t.finishSpyAction(g);
            }
            trace(mode, "first", g, p, q);
            t.finishStack(g);
            trace(mode, "resolved", g, p, q);
            advance(t, g, PhaseType.COMBAT_DAMAGE);
            trace(mode, "damage", g, p, q);
            advance(t, g, PhaseType.CLEANUP);
            trace(mode, "cleanup", g, p, q);
        }
        retaliation(t);
        liege(t);
        combatRemoval(t);
    }

    static long benchmark(CastingTrace t) {
        Game g = t.initAndCreateGame();
        Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
        p.setTeam(1);
        q.setTeam(0);
        p.setLife(20, null);
        q.setLife(20, null);
        Card attacker = t.addCard("Sidewinder Sliver", p);
        Card survivor = t.addCard("Sidewinder Sliver", p);
        Card giant = t.addCard("Hill Giant", q);
        attacker.setSickness(false);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
        p.runWithController(
                () -> advance(t, g, PhaseType.COMBAT_DECLARE_ATTACKERS),
                new PlayerControllerAi(g, p, p.getLobbyPlayer()) {
                    @Override
                    public void declareAttackers(Player who, Combat combat) {
                        combat.addAttacker(attacker, q);
                    }
                });
        var defender =
                new PlayerControllerAi(g, q, q.getLobbyPlayer()) {
                    @Override
                    public void declareBlockers(Player who, Combat combat) {
                        combat.addBlocker(attacker, giant);
                    }
                };
        long start = System.nanoTime();
        q.runWithController(() -> advance(t, g, PhaseType.COMBAT_DECLARE_BLOCKERS), defender);
        if (g.getStack().size() != 2) throw new AssertionError("expected two flanking triggers");
        t.finishStack(g);
        advance(t, g, PhaseType.COMBAT_DAMAGE);
        long elapsed = System.nanoTime() - start;
        if (!attacker.isInZone(ZoneType.Graveyard)
                || !giant.isInZone(ZoneType.Graveyard)
                || !survivor.isInZone(ZoneType.Battlefield)
                || survivor.getAmountOfKeyword(Keyword.FLANKING) != 1
                || p.getLife() != 20
                || q.getLife() != 20
                || !g.getStack().isEmpty()) throw new AssertionError("flanking combat");
        return elapsed;
    }

    private static void combatRemoval(CastingTrace t) {
        for (String mode :
                List.of("exile", "sweep", "regenerate", "own-damage", "end-step", "next-upkeep")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1);
            q.setTeam(0);
            p.setLife(20, null);
            q.setLife(20, null);
            Card giant = t.addCard("Hill Giant", q),
                    boa = t.addCard("River Boa", q),
                    bear = t.addCard("Grizzly Bears", q);
            Card mage = t.addCard("Prodigal Pyromancer", p);
            giant.setSickness(false);
            boa.setSickness(false);
            mage.setSickness(false);
            t.addCards("Plains", 4, p);
            t.addCard("Forest", q);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1, q);
            if (mode.equals("own-damage")) {
                SpellAbility ping =
                        mage.getSpellAbilities().stream()
                                .filter(SpellAbility::isActivatedAbility)
                                .findFirst()
                                .orElseThrow()
                                .copy();
                ping.setActivatingPlayer(p);
                if (!((PlayerControllerAi) p.getController())
                        .playWithRollback(ping, sa -> sa.getTargets().add(p)))
                    throw new AssertionError(mode);
                t.finishStack(g);
            }
            q.runWithController(
                    () -> advance(t, g, PhaseType.COMBAT_DECLARE_ATTACKERS),
                    new PlayerControllerAi(g, q, q.getLobbyPlayer()) {
                        @Override
                        public void declareAttackers(Player who, Combat combat) {
                            combat.addAttacker(giant, p);
                            combat.addAttacker(boa, p);
                        }
                    });
            p.runWithController(
                    () -> advance(t, g, PhaseType.COMBAT_DAMAGE),
                    new PlayerControllerAi(g, p, p.getLobbyPlayer()) {
                        @Override
                        public void declareBlockers(Player who, Combat combat) {}
                    });
            String label = "combat-removal-" + mode;
            trace(label, "damage", g, p, q);
            if (mode.equals("end-step")) advance(t, g, PhaseType.END_OF_TURN);
            if (mode.equals("next-upkeep")
                    && !g.getPhaseHandler()
                            .devAdvanceThroughTurnEnd(PhaseType.UPKEEP, () -> t.finishStack(g)))
                throw new AssertionError(mode);
            Card exile = t.addCardToZone("Reciprocate", p, ZoneType.Hand);
            SpellAbility test = exile.getFirstSpellAbility().copy();
            test.setActivatingPlayer(p);
            System.out.println(
                    "TRACE "
                            + label
                            + "-targets|"
                            + test.canTarget(giant)
                            + "/"
                            + test.canTarget(boa)
                            + "/"
                            + test.canTarget(bear)
                            + "/"
                            + test.canTarget(mage));
            if (!mode.equals("next-upkeep")) {
                if (mode.equals("exile")) {
                    if (!t.cast(exile, p, sa -> sa.getTargets().add(boa)))
                        throw new AssertionError(mode);
                } else {
                    if (!t.cast(t.addCardToZone("Retaliate", p, ZoneType.Hand), p, sa -> {}))
                        throw new AssertionError(mode);
                }
                if (mode.equals("regenerate")) {
                    SpellAbility regen =
                            boa.getSpellAbilities().stream()
                                    .filter(SpellAbility::isActivatedAbility)
                                    .findFirst()
                                    .orElseThrow()
                                    .copy();
                    regen.setActivatingPlayer(q);
                    if (!((PlayerControllerAi) q.getController()).playWithRollback(regen, null))
                        throw new AssertionError(mode);
                }
                t.finishStack(g);
            }
            trace(label, "done", g, p, q);
            String exiled =
                    q.getCardsIn(ZoneType.Exile).stream()
                            .map(Card::getName)
                            .sorted()
                            .collect(Collectors.joining(","));
            System.out.println("TRACE " + label + "-exile|" + exiled);
        }
    }

    private static void liege(CastingTrace t) {
        for (String mode :
                List.of(
                        "accept",
                        "decline",
                        "two-lieges",
                        "bounce",
                        "countered",
                        "doubled",
                        "opponent-upkeep")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1);
            q.setTeam(0);
            p.setLife(20, null);
            q.setLife(20, null);
            Card liege = t.addCard("Creakwood Liege", p);
            if (mode.equals("two-lieges")) t.addCard("Creakwood Liege", p);
            if (mode.equals("doubled")) t.addCard("Doubling Season", p);
            t.addCard("Grizzly Bears", p);
            t.addCard("Scathe Zombies", p);
            t.addCard("Grizzly Bears", q);
            t.addCard("Island", q);
            g.getPhaseHandler().devModeSet(PhaseType.UNTAP, mode.equals("opponent-upkeep") ? q : p);
            advance(t, g, PhaseType.UPKEEP);
            String label = "liege-" + mode;
            trace(label, "upkeep", g, p, q);
            if (mode.equals("bounce")) {
                if (!t.cast(
                        t.addCardToZone("Unsummon", q, ZoneType.Hand),
                        q,
                        sa -> sa.getTargets().add(liege))) throw new AssertionError(mode);
                g.getStack().resolveStack();
                t.finishSpyAction(g);
            } else if (mode.equals("countered")) {
                SpellAbility trigger = g.getStack().iterator().next().getSpellAbility();
                if (!t.cast(
                        t.addCardToZone("Stifle", q, ZoneType.Hand),
                        q,
                        sa -> sa.getTargets().add(trigger))) throw new AssertionError(mode);
            }
            p.runWithController(
                    () -> t.finishStack(g),
                    new PlayerControllerAi(g, p, p.getLobbyPlayer()) {
                        @Override
                        public boolean confirmTrigger(forge.game.trigger.WrappedAbility trigger) {
                            return !mode.equals("decline");
                        }
                    });
            trace(label, "done", g, p, q);
        }
    }

    private static void retaliation(CastingTrace t) {
        for (String mode :
                List.of(
                        "pierce",
                        "own-source",
                        "other-player",
                        "to-creature",
                        "stifled",
                        "source-gone",
                        "victim-gone",
                        "shroud",
                        "prevented")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1);
            q.setTeam(0);
            p.setLife(20, null);
            q.setLife(20, null);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
            Card spear = t.addCard("Spear of Heliod", p);
            Player shooter = mode.equals("own-source") ? p : q;
            Card mage = t.addCard("Prodigal Pyromancer", shooter);
            mage.setSickness(false);
            Card bear = t.addCard("Grizzly Bears", q);
            t.addCards("Plains", 3, p);
            t.addCards("Plains", 2, q);
            t.addCard("Island", q);
            if (mode.equals("prevented")) {
                if (!t.cast(
                        t.addCardToZone("Mending Hands", q, ZoneType.Hand),
                        q,
                        sa -> sa.getTargets().add(p))) throw new AssertionError(mode);
            }
            t.finishStack(g);
            SpellAbility destroy =
                    spear.getSpellAbilities().stream()
                            .filter(SpellAbility::isActivatedAbility)
                            .findFirst()
                            .orElseThrow()
                            .copy();
            destroy.setActivatingPlayer(p);
            if (destroy.canTarget(mage)) throw new AssertionError("mage dealt no damage");
            SpellAbility ping =
                    mage.getSpellAbilities().stream()
                            .filter(SpellAbility::isActivatedAbility)
                            .findFirst()
                            .orElseThrow()
                            .copy();
            ping.setActivatingPlayer(shooter);
            if (!((PlayerControllerAi) shooter.getController())
                    .playWithRollback(
                            ping,
                            sa ->
                                    sa.getTargets()
                                            .add(
                                                    mode.equals("to-creature")
                                                            ? bear
                                                            : mode.equals("other-player") ? q : p)))
                throw new AssertionError(mode);
            t.finishStack(g);
            String label = "retaliation-" + mode;
            trace(label, "damage", g, p, q);
            boolean valid = destroy.canTarget(mage);
            System.out.println("TRACE " + label + "-legal|" + valid);
            if (valid) {
                if (!((PlayerControllerAi) p.getController())
                        .playWithRollback(destroy, sa -> sa.getTargets().add(mage)))
                    throw new AssertionError(mode);
                if (mode.equals("stifled")) {
                    SpellAbility target = g.getStack().iterator().next().getSpellAbility();
                    if (!t.cast(
                            t.addCardToZone("Stifle", q, ZoneType.Hand),
                            q,
                            sa -> sa.getTargets().add(target))) throw new AssertionError(mode);
                } else if (mode.equals("source-gone")
                        || mode.equals("victim-gone")
                        || mode.equals("shroud")) {
                    String name =
                            mode.equals("source-gone")
                                    ? "Disenchant"
                                    : mode.equals("victim-gone") ? "Unsummon" : "Mage's Guile";
                    if (!t.cast(
                            t.addCardToZone(name, q, ZoneType.Hand),
                            q,
                            sa -> sa.getTargets().add(mode.equals("source-gone") ? spear : mage)))
                        throw new AssertionError(mode);
                }
            }
            trace(label, "stack", g, p, q);
            t.finishStack(g);
            trace(label, "done", g, p, q);
        }
    }
}
