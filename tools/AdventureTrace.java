package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;
import java.util.stream.Collectors;

final class AdventureTrace {
    private static String names(Player p, ZoneType zone) {
        return p.getCardsIn(zone).stream().map(Card::getName).sorted().collect(Collectors.joining(","));
    }

    private static void trace(String mode, String step, Game game, Player p, Player q) {
        var top = game.getStack().isEmpty() ? null : game.getStack().peekAbility().getHostCard();
        Card exiled = p.getCardsIn(ZoneType.Exile).stream().findFirst().orElse(null);
        String effect = p.getCardsIn(ZoneType.Command).stream().map(Card::getName)
            .filter(name -> name.endsWith("'s Adventure")).map(name -> name.replaceFirst(" \\(\\d+\\)", ""))
            .findFirst().orElse("");
        System.out.printf("TRACE adventure-%s-%s|%s|%d|%s|%s|%s|%s|%d|%d|%b|%b|%s%n",
            mode, step, top == null ? "" : top.getName(), top == null ? 0 : top.getCMC(),
            names(p, ZoneType.Hand), names(p, ZoneType.Exile), names(p, ZoneType.Graveyard),
            names(q, ZoneType.Graveyard), p.getCreaturesInPlay().size(), q.getCardsIn(ZoneType.Library).size(),
            exiled != null && !exiled.mayPlay(p).isEmpty(), exiled != null && !exiled.mayPlay(q).isEmpty(), effect);
    }

    static void run(CastingTrace t) {
        for (String mode : List.of("resolve", "wrong-mana", "counter", "remand", "front", "lost-target")) {
            Game game = t.initAndCreateGame();
            Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
            p.setTeam(1);
            q.setTeam(0);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
            boolean trick = mode.equals("lost-target");
            t.addCard(trick ? "Mountain" : "Island", p);
            t.addCard(mode.equals("wrong-mana") ? "Forest" : "Island", p);
            t.addCards("Island", 2, q);
            for (int i = 0; i < 10; i++) t.addCardToZone("Forest", q, ZoneType.Library);
            Card target = trick ? t.addCard("Grizzly Bears", q) : null;
            Card card = t.addCardToZone(trick ? "Rimrock Knight" : "Merfolk Secretkeeper", p, ZoneType.Hand);
            if (mode.equals("front")) {
                if (!t.cast(card, p, sa -> {})) throw new AssertionError(mode);
            } else {
                var spell = card.getAllPossibleAbilities(p, false).stream().filter(SpellAbility::isAdventure).findFirst().orElseThrow();
                spell.setActivatingPlayer(p);
                if (!((PlayerControllerAi)p.getController()).playWithRollback(spell, sa -> {
                    sa.resetTargets();
                    if (target == null) sa.getTargets().add(q); else sa.getTargets().add(target);
                })) throw new AssertionError(mode);
            }
            trace(mode, "stack", game, p, q);
            if (trick) game.getAction().moveToHand(target, null);
            if (mode.equals("counter") || mode.equals("remand")) {
                var spell = game.getStack().peekAbility();
                if (!t.cast(t.addCardToZone(mode.equals("counter") ? "Counterspell" : "Remand", q, ZoneType.Hand),
                            q, sa -> sa.getTargets().add(spell))) throw new AssertionError(mode);
            }
            t.finishStack(game);
            trace(mode, "done", game, p, q);
            if (mode.equals("resolve") || mode.equals("wrong-mana")) {
                Card exiled = p.getCardsIn(ZoneType.Exile).getFirst();
                var options = exiled.getAllPossibleAbilities(p, false);
                var front = options.stream().filter(sa -> sa.isSpell() && sa.getMayPlay() != null).findFirst().orElseThrow();
                front.setActivatingPlayer(p);
                boolean cast = ((PlayerControllerAi)p.getController()).playWithRollback(front, null);
                System.out.printf("TRACE adventure-%s-recast|%b|%b%n", mode, options.stream().anyMatch(SpellAbility::isAdventure), cast);
                t.finishStack(game);
                trace(mode, "after-recast", game, p, q);
            }
        }
        for (boolean spent : List.of(false, true)) {
            Game game = t.initAndCreateGame();
            Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
            p.setTeam(1);
            q.setTeam(0);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
            t.addCards("Mountain", 4, p);
            if (spent) p.playLand(t.addCardToZone("Forest", p, ZoneType.Hand), null);
            Card town = t.addCardToZone("Lindblum, Industrial Regency", p, ZoneType.Hand);
            var siege = town.getAllPossibleAbilities(p, false).stream().filter(SpellAbility::isAdventure).findFirst().orElseThrow();
            siege.setActivatingPlayer(p);
            if (!((PlayerControllerAi)p.getController()).playWithRollback(siege, null)) throw new AssertionError("Mage Siege");
            t.finishStack(game);
            town = p.getCardsIn(ZoneType.Exile).getFirst();
            boolean legal = p.canPlayLand(town, false, null);
            if (legal) town = p.playLand(town, null);
            t.finishSpyAction(game);
            System.out.printf("TRACE adventure-land-%b|%b|%b|%b|%d|%d%n", spent, legal,
                town.isInPlay(), town.isTapped(), p.getCreaturesInPlay().size(), p.getCardsIn(ZoneType.Exile).size());
            int life = q.getLife();
            if (!t.cast(t.addCardToZone("Memnite", p, ZoneType.Hand), p, null)) throw new AssertionError("Memnite");
            t.finishStack(game);
            int afterCreature = q.getLife();
            if (!t.cast(t.addCardToZone("Shock", p, ZoneType.Hand), p, sa -> sa.getTargets().add(q))) throw new AssertionError("Shock");
            t.finishStack(game);
            System.out.printf("TRACE adventure-wizard-%b|%d|%d%n", spent, life-afterCreature, afterCreature-q.getLife());
        }
    }
}
