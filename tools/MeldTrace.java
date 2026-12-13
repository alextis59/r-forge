package forge.ai;

import forge.game.Game;
import forge.game.ability.AbilityKey;
import forge.game.card.Card;
import forge.game.keyword.Keyword;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.trigger.TriggerType;
import forge.game.zone.ZoneType;
import java.util.List;
import java.util.stream.Collectors;

final class MeldTrace {
    private static String cards(Player p, ZoneType zone) {
        return p.getCardsIn(zone).stream().map(Card::getName).sorted().collect(Collectors.joining(","));
    }

    private static void trace(String mode, String step, Game game, Player p, Player q) {
        String creatures = p.getCreaturesInPlay().stream().map(c -> c.getName() + "/" + c.getNetPower()
            + "/" + c.getNetToughness() + "/" + c.getCMC() + "/" + c.hasKeyword(Keyword.MENACE)
            + "/" + (c.getMeldedWith() != null)).sorted().collect(Collectors.joining(","));
        System.out.printf("TRACE meld-%s-%s|%s|%s|%s|%s|%s|%d%n", mode, step, creatures,
            cards(p, ZoneType.Hand), cards(p, ZoneType.Exile), cards(p, ZoneType.Graveyard),
            cards(q, ZoneType.Graveyard), game.getStack().size());
    }

    private static void stifle(CastingTrace t, Game game, Player q) {
        var ability = game.getStack().peekAbility();
        if (!t.cast(t.addCardToZone("Stifle", q, ZoneType.Hand), q, sa -> sa.getTargets().add(ability)))
            throw new AssertionError("counter meld ability");
    }

    private static void phaseTrigger(CastingTrace t, Game game, Player p, PhaseType phase) {
        game.getPhaseHandler().devModeSet(phase, p);
        game.getTriggerHandler().resetActiveTriggers();
        var params = AbilityKey.newMap();
        params.put(AbilityKey.Phase, phase);
        params.put(AbilityKey.Player, p);
        game.getTriggerHandler().runTrigger(TriggerType.Phase, params, false);
        t.finishSpyAction(game);
    }

    private static void angels(CastingTrace t) {
        for (String mode : List.of("angels", "human", "no-angel", "stifle-return", "stifle-meld",
                "counter-bruna", "angel-gone", "destroy-brisela", "restrict")) {
            Game game = t.initAndCreateGame();
            Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
            p.setTeam(1);
            q.setTeam(0);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
            t.addCards("Plains", 7, p);
            t.addCards("Island", 2, q);
            t.addCards("Mountain", 4, q);
            t.addCards("Plains", 4, q);
            t.addCardToZone("Grizzly Bears", p, ZoneType.Graveyard);
            t.addCardToZone("Serra Angel", q, ZoneType.Graveyard);
            Card target = mode.equals("no-angel") ? null : t.addCardToZone(mode.equals("human")
                ? "Midnight Scavengers" : "Gisela, the Broken Blade", p, ZoneType.Graveyard);
            Card bruna = t.addCardToZone("Bruna, the Fading Light", p, ZoneType.Hand);
            if (!t.cast(bruna, p, sa -> {})) throw new AssertionError("cast Bruna");
            t.finishSpyAction(game);
            trace(mode, "cast", game, p, q);
            if (mode.equals("stifle-return")) stifle(t, game, q);
            if (mode.equals("angel-gone")) game.getAction().exile(target, null, null);
            if (mode.equals("counter-bruna")) {
                var spell = game.getStack().iterator();
                var brunaSpell = java.util.stream.StreamSupport.stream(
                    java.util.Spliterators.spliteratorUnknownSize(spell, 0), false)
                    .map(item -> item.getSpellAbility()).filter(sa -> sa.isSpell()).findFirst().orElseThrow();
                if (!t.cast(t.addCardToZone("Counterspell", q, ZoneType.Hand), q,
                        sa -> sa.getTargets().add(brunaSpell))) throw new AssertionError("counter Bruna");
            }
            t.finishStack(game);
            trace(mode, "settled", game, p, q);
            phaseTrigger(t, game, p, PhaseType.END_OF_TURN);
            trace(mode, "end", game, p, q);
            if (mode.equals("stifle-meld")) stifle(t, game, q);
            t.finishStack(game);
            trace(mode, "resolved", game, p, q);
            if (mode.equals("restrict")) {
                for (String name : List.of("Lightning Bolt", "Lightning Blast")) {
                    Card spell = t.addCardToZone(name, q, ZoneType.Hand);
                    var ability = spell.getFirstSpellAbility();
                    ability.setActivatingPlayer(q);
                    boolean allowed = ability.checkRestrictions(spell, q) && ability.canPlay();
                    if (allowed && !t.cast(spell, q, sa -> sa.getTargets().add(p))) throw new AssertionError(name);
                    t.finishStack(game);
                    System.out.printf("TRACE meld-restrict-%s|%b|%s%n", name, allowed, cards(q, ZoneType.Graveyard));
                }
            }
            if (mode.equals("destroy-brisela")) {
                game.getPhaseHandler().devModeSet(PhaseType.MAIN1, q);
                if (!t.cast(t.addCardToZone("Wrath of God", q, ZoneType.Hand), q, sa -> {})) throw new AssertionError("Wrath");
                t.finishStack(game);
                trace(mode, "departed", game, p, q);
            }
        }
        for (String mode : List.of("rager", "stifle-rager")) {
            Game game = t.initAndCreateGame();
            Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
            p.setTeam(1);
            q.setTeam(0);
            p.setLife(20, null);
            t.addCards("Swamp", 3, p);
            t.addCard("Island", q);
            t.addCardToZone("Plains", p, ZoneType.Library);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
            if (!t.cast(t.addCardToZone("Phyrexian Rager", p, ZoneType.Hand), p, sa -> {})) throw new AssertionError(mode);
            game.getStack().resolveStack();
            t.finishSpyAction(game);
            if (mode.equals("stifle-rager")) stifle(t, game, q);
            t.finishStack(game);
            System.out.printf("TRACE meld-%s-draw|%d|%s%n", mode, p.getLife(), cards(p, ZoneType.Hand));
        }
    }

    static void run(CastingTrace t) {
        for (String mode : List.of("meld", "bounce", "destroy", "counter", "missing", "opponents",
                "interrupted", "entry-counter", "cleanup", "clone", "token", "extra-partner", "source-gone")) {
            Game game = t.initAndCreateGame();
            Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
            p.setTeam(1);
            q.setTeam(0);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
            t.addCard("Grizzly Bears", p);
            t.addCards("Swamp", 3, q);
            t.addCards("Island", 2, q);
            t.addCards("Island", 4, p);
            Card rats = t.addCard("Graf Rats", p);
            Card partner = mode.equals("missing") ? null
                : t.addCard("Midnight Scavengers", mode.equals("opponents") ? q : p);
            if (mode.equals("extra-partner")) t.addCard("Midnight Scavengers", p);
            if (mode.equals("token")) partner.setGamePieceType(forge.card.GamePieceType.TOKEN);

            phaseTrigger(t, game, p, PhaseType.COMBAT_BEGIN);
            trace(mode, "begin", game, p, q);
            if (mode.equals("interrupted")) game.getAction().moveToHand(partner, null);
            if (mode.equals("source-gone")) game.getAction().moveToHand(rats, null);
            if (mode.equals("counter")) stifle(t, game, q);
            if (mode.equals("entry-counter")) {
                game.getStack().resolveStack();
                t.finishSpyAction(game);
                trace(mode, "entered", game, p, q);
                stifle(t, game, q);
            }
            t.finishStack(game);
            trace(mode, "resolved", game, p, q);
            if (mode.equals("destroy") || mode.equals("bounce")) {
                Card combined = p.getCreaturesInPlay().stream().filter(c -> c.getMeldedWith() != null).findFirst().orElseThrow();
                String spell = mode.equals("destroy") ? "Murder" : "Unsummon";
                if (!t.cast(t.addCardToZone(spell, q, ZoneType.Hand), q, sa -> sa.getTargets().add(combined)))
                    throw new AssertionError(spell);
                t.finishStack(game);
                trace(mode, "departed", game, p, q);
            }
            if (mode.equals("cleanup")) {
                t.addCard("Hill Giant", p);
                game.getPhaseHandler().devModeSet(PhaseType.END_OF_TURN, p);
                if (!game.getPhaseHandler().devAdvanceToPhase(PhaseType.CLEANUP, () -> t.finishStack(game)))
                    throw new AssertionError("cleanup after meld");
                trace(mode, "cleaned", game, p, q);
            }
            if (mode.equals("clone")) {
                game.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
                if (!t.cast(t.addCardToZone("Clone", p, ZoneType.Hand), p, sa -> {})) throw new AssertionError("Clone");
                t.finishStack(game);
                trace(mode, "copied", game, p, q);
            }
        }
        for (String mode : List.of("recover", "no-target", "target-gone")) {
            Game game = t.initAndCreateGame();
            Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
            p.setTeam(1);
            q.setTeam(0);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
            t.addCards("Swamp", 5, p);
            t.addCardToZone("Hill Giant", p, ZoneType.Graveyard);
            Card target = mode.equals("no-target") ? null : t.addCardToZone("Centaur Courser", p, ZoneType.Graveyard);
            if (!t.cast(t.addCardToZone("Midnight Scavengers", p, ZoneType.Hand), p, sa -> {}))
                throw new AssertionError("Midnight Scavengers");
            game.getStack().resolveStack();
            t.finishSpyAction(game);
            trace(mode, "entered", game, p, q);
            if (mode.equals("target-gone")) game.getAction().exile(target, null, null);
            t.finishStack(game);
            trace(mode, "resolved", game, p, q);
        }
        angels(t);
    }
}
