package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.cost.Cost;
import forge.game.cost.CostPayment;
import forge.game.keyword.Keyword;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import forge.util.collect.FCollectionView;

import java.util.List;

final class RiotTrace {
    static void run(CastingTrace t) {
        for (String mode :
                List.of(
                        "natural",
                        "both",
                        "two-rhythms",
                        "lethal",
                        "main-two",
                        "haste",
                        "mixed",
                        "scales",
                        "season",
                        "solemnity",
                        "protected",
                        "lost-source",
                        "opponent",
                        "noncreature",
                        "token")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1);
            q.setTeam(0);
            p.setLife(20, null);
            q.setLife(mode.equals("lethal") || mode.equals("main-two") ? 1 : 20, null);
            Player caster = mode.equals("opponent") ? q : p;
            g.getPhaseHandler()
                    .devModeSet(
                            mode.equals("main-two") ? PhaseType.MAIN2 : PhaseType.MAIN1, caster);
            Card rhythm = mode.equals("natural") ? null : t.addCard("Rhythm of the Wild", p);
            if (mode.equals("two-rhythms")) t.addCard("Rhythm of the Wild", p);
            if (mode.equals("scales")) t.addCard("Hardened Scales", p);
            if (mode.equals("season")) t.addCard("Doubling Season", p);
            if (mode.equals("solemnity")) t.addCard("Solemnity", q);
            t.addCards("Mountain", 2, caster);
            t.addCards("Forest", 2, caster);
            Player opponent = caster == p ? q : p;
            t.addCards("Island", 2, opponent);
            t.addCards("Forest", 2, opponent);
            String name =
                    mode.equals("noncreature")
                            ? "Disenchant"
                            : mode.equals("token") ? "Raise the Alarm" : "Zhur-Taa Goblin";
            t.addCard("Plains", caster);
            Card spell = t.addCardToZone(name, caster, ZoneType.Hand);
            if (!t.cast(
                    spell,
                    caster,
                    sa -> {
                        if (mode.equals("noncreature")) sa.getTargets().add(rhythm);
                    })) throw new AssertionError(mode);
            if (List.of("protected", "lost-source", "opponent", "noncreature").contains(mode)) {
                SpellAbility target = g.getStack().iterator().next().getSpellAbility();
                if (!t.cast(
                        t.addCardToZone("Counterspell", opponent, ZoneType.Hand),
                        opponent,
                        sa -> sa.getTargets().add(target))) throw new AssertionError(mode);
                if (mode.equals("lost-source")
                        && !t.cast(
                                t.addCardToZone("Naturalize", opponent, ZoneType.Hand),
                                opponent,
                                sa -> sa.getTargets().add(rhythm))) throw new AssertionError(mode);
            }
            if (mode.equals("haste") || mode.equals("mixed")) {
                caster.runWithController(
                        () -> t.finishStack(g),
                        new PlayerControllerAi(g, caster, caster.getLobbyPlayer()) {
                            int calls = 0;

                            @Override
                            public boolean payCostToPreventEffect(
                                    Cost cost,
                                    SpellAbility sa,
                                    boolean paid,
                                    FCollectionView<Player> payers) {
                                if (!sa.isKeyword(Keyword.RIOT))
                                    return super.payCostToPreventEffect(cost, sa, paid, payers);
                                if (!mode.equals("mixed") || calls++ == 0) return false;
                                return new CostPayment(cost, sa)
                                        .payComputerCosts(new AiCostDecision(caster, sa, true));
                            }
                        });
            } else t.finishStack(g);
            String bodies =
                    caster.getCreaturesInPlay().stream()
                            .map(
                                    c ->
                                            c.getName()
                                                    + "/"
                                                    + c.getCounters(CounterEnumType.P1P1)
                                                    + "/"
                                                    + c.getAmountOfKeyword(Keyword.HASTE)
                                                    + "/"
                                                    + c.getAmountOfKeyword(Keyword.RIOT)
                                                    + "/"
                                                    + c.getNetPower())
                            .sorted()
                            .collect(java.util.stream.Collectors.joining(","));
            String grave =
                    caster.getCardsIn(ZoneType.Graveyard).stream()
                            .map(Card::getName)
                            .sorted()
                            .collect(java.util.stream.Collectors.joining(","));
            System.out.println(
                    "TRACE riot-" + mode + "|" + bodies + "|" + grave + "|" + g.getStack().size());
        }
        conditionalDamage(t);
        spider(t);
    }

    private static void conditionalDamage(CastingTrace t) {
        for (String mode :
                List.of(
                        "counter",
                        "haste",
                        "mage-gone",
                        "unrest-gone",
                        "opposing-mage",
                        "ordinary-spell")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1);
            q.setTeam(0);
            p.setLife(20, null);
            q.setLife(20, null);
            Player shooter = mode.equals("opposing-mage") ? q : p;
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1, shooter);
            Card unrest = t.addCard("Uncivil Unrest", p);
            if (mode.equals("opposing-mage")) t.addCard("Rhythm of the Wild", q);
            t.addCard("Fervor", shooter);
            t.addCards("Mountain", 4, shooter);
            t.addCard("Island", q);
            t.addCards("Forest", 2, q);
            if (!t.cast(
                    t.addCardToZone("Prodigal Pyromancer", shooter, ZoneType.Hand),
                    shooter,
                    sa -> {})) throw new AssertionError(mode);
            if (mode.equals("haste")) {
                shooter.runWithController(
                        () -> t.finishStack(g),
                        new PlayerControllerAi(g, shooter, shooter.getLobbyPlayer()) {
                            @Override
                            public boolean payCostToPreventEffect(
                                    Cost cost,
                                    SpellAbility sa,
                                    boolean paid,
                                    FCollectionView<Player> payers) {
                                return !sa.isKeyword(Keyword.RIOT)
                                        && super.payCostToPreventEffect(cost, sa, paid, payers);
                            }
                        });
            } else t.finishStack(g);
            Card mage = shooter.getCreaturesInPlay().getFirst();
            if (mode.equals("ordinary-spell")) {
                if (!t.cast(
                        t.addCardToZone("Shock", p, ZoneType.Hand),
                        p,
                        sa -> sa.getTargets().add(q))) throw new AssertionError(mode);
            } else {
                var ping =
                        mage.getSpellAbilities().stream()
                                .filter(SpellAbility::isActivatedAbility)
                                .findFirst()
                                .orElseThrow()
                                .copy();
                ping.setActivatingPlayer(shooter);
                if (!((PlayerControllerAi) shooter.getController())
                        .playWithRollback(ping, sa -> sa.getTargets().add(q)))
                    throw new AssertionError(mode);
            }
            if (mode.equals("mage-gone")
                    && !t.cast(
                            t.addCardToZone("Unsummon", q, ZoneType.Hand),
                            q,
                            sa -> sa.getTargets().add(mage))) throw new AssertionError(mode);
            if (mode.equals("unrest-gone")
                    && !t.cast(
                            t.addCardToZone("Naturalize", q, ZoneType.Hand),
                            q,
                            sa -> sa.getTargets().add(unrest))) throw new AssertionError(mode);
            t.finishStack(g);
            CastingTrace.traceCreatureBoard("unrest", mode, g, p, q);
        }
    }

    private static void spider(CastingTrace t) {
        for (String mode :
                List.of(
                        "other-spider",
                        "opposing-spider",
                        "ordinary-creature",
                        "counterspell",
                        "stifle",
                        "stifle-after-bounce",
                        "prevention")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1);
            q.setTeam(0);
            p.setLife(20, null);
            q.setLife(20, null);
            Player actor = mode.equals("opposing-spider") ? q : p;
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
            t.addCards("Mountain", 2, p);
            if (!t.cast(t.addCardToZone("Spider-Punk", p, ZoneType.Hand), p, sa -> {}))
                throw new AssertionError(mode);
            t.finishStack(g);
            Card punk = p.getCreaturesInPlay().getFirst();
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
            t.addCards("Forest", 4, actor);
            t.addCard("Mountain", p);
            t.addCards("Island", 3, q);
            t.addCard("Plains", q);
            if (mode.contains("spider") || mode.equals("ordinary-creature")) {
                String name = mode.equals("ordinary-creature") ? "Grizzly Bears" : "Giant Spider";
                if (!t.cast(t.addCardToZone(name, actor, ZoneType.Hand), actor, sa -> {}))
                    throw new AssertionError(mode);
            } else if (mode.startsWith("stifle")) {
                var mage = t.addCard("Prodigal Pyromancer", p);
                mage.setSickness(false);
                var ping =
                        mage.getSpellAbilities().stream()
                                .filter(SpellAbility::isActivatedAbility)
                                .findFirst()
                                .orElseThrow()
                                .copy();
                ping.setActivatingPlayer(p);
                if (!((PlayerControllerAi) p.getController())
                        .playWithRollback(ping, sa -> sa.getTargets().add(q)))
                    throw new AssertionError(mode);
                var top = g.getStack().iterator().next().getSpellAbility();
                if (!t.cast(
                        t.addCardToZone("Stifle", q, ZoneType.Hand),
                        q,
                        sa -> sa.getTargets().add(top))) throw new AssertionError(mode);
                if (mode.equals("stifle-after-bounce")
                        && !t.cast(
                                t.addCardToZone("Unsummon", q, ZoneType.Hand),
                                q,
                                sa -> sa.getTargets().add(punk))) throw new AssertionError(mode);
            } else {
                if (mode.equals("prevention")) {
                    if (!t.cast(
                            t.addCardToZone("Mending Hands", q, ZoneType.Hand),
                            q,
                            sa -> sa.getTargets().add(q))) throw new AssertionError(mode);
                    t.finishStack(g);
                }
                if (!t.cast(
                        t.addCardToZone("Shock", p, ZoneType.Hand),
                        p,
                        sa -> sa.getTargets().add(q))) throw new AssertionError(mode);
                if (mode.equals("counterspell")) {
                    var top = g.getStack().iterator().next().getSpellAbility();
                    if (!t.cast(
                            t.addCardToZone("Counterspell", q, ZoneType.Hand),
                            q,
                            sa -> sa.getTargets().add(top))) throw new AssertionError(mode);
                }
            }
            t.finishStack(g);
            CastingTrace.traceCreatureBoard("spider", mode, g, p, q);
        }
    }
}
