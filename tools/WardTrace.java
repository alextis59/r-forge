package forge.ai;

import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.List;

final class WardTrace {
    private static void state(String mode, String step, Game g, Player caster, Player targetOwner, String name) {
        Card body = targetOwner.getCreaturesInPlay().stream().filter(c -> c.getName().equals(name)).findFirst().orElse(null);
        var grave = caster.getCardsIn(ZoneType.Graveyard).stream().map(Card::getName).sorted().toList();
        System.out.printf("TRACE ward-%s-%s|%d|%d|%d|%d|%s|%s%n", mode, step, g.getStack().size(),
                caster.getLife(), caster.getLandsInPlay().stream().filter(Card::isTapped).count(),
                body == null ? -1 : body.getDamage(), String.join(",", grave),
                String.join(",", caster.getCardsIn(ZoneType.Hand).stream().map(Card::getName).sorted().toList()));
    }

    static void run(CastingTrace t) {
        for (String mode : List.of("pay", "short", "stifled", "bounce", "own", "area", "uncounterable",
                "life", "low-life", "discard", "spare-land", "no-hand", "activated")) {
            Game game = t.initAndCreateGame();
            Player caster = game.getPlayers().get(1), defender = game.getPlayers().get(0);
            caster.setTeam(1); defender.setTeam(0);
            caster.setLife(mode.equals("low-life") ? 6 : 20,null); defender.setLife(20,null);
            Player owner = mode.equals("own") ? caster : defender;
            String name = switch (mode) {
                case "life", "low-life" -> "Owlin Shieldmage";
                case "discard", "spare-land", "no-hand" -> "Spectral Snatcher";
                default -> "Waterfall Aerialist";
            };
            Card body = t.addCard(name, owner);
            int mountains = switch (mode) {
                case "short", "stifled", "bounce" -> 1;
                case "uncounterable" -> 8;
                case "spare-land" -> 7;
                default -> 3;
            };
            t.addCards("Mountain", mountains, caster);
            if (mode.equals("stifled")) t.addCard("Island", caster);
            if (mode.equals("bounce")) t.addCard("Island", defender);
            if (mode.equals("discard") || mode.equals("spare-land")) t.addCardToZone("Plains", caster, ZoneType.Hand);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, caster);
            if (mode.equals("activated")) {
                Card source = t.addCard("Prodigal Pyromancer", caster);
                source.setSickness(false);
                var shot = source.getSpellAbilities().stream().filter(a -> a.getApi() == ApiType.DealDamage).findFirst().orElseThrow();
                shot.setActivatingPlayer(caster);
                if (!((PlayerControllerAi)caster.getController()).playWithRollback(shot, a -> a.getTargets().add(body))) {
                    throw new AssertionError(mode);
                }
            } else {
                String spell = mode.equals("area") ? "Pyroclasm" : mode.equals("uncounterable") ? "Banefire" : "Shock";
                var card = t.addCardToZone(spell, caster, ZoneType.Hand);
                if (mode.equals("uncounterable")) card.getFirstSpellAbility().setXManaCostPaid(5);
                if (!t.cast(card, caster, a -> {
                    if (mode.equals("uncounterable")) a.setXManaCostPaid(5);
                    if (!mode.equals("area")) a.getTargets().add(body);
                })) throw new AssertionError(mode);
            }
            t.finishSpyAction(game);
            state(mode, "announced", game, caster, owner, name);
            if (mode.equals("stifled")) {
                var trigger = game.getStack().peekAbility();
                if (!t.cast(t.addCardToZone("Stifle", caster, ZoneType.Hand), caster, a -> a.getTargets().add(trigger))) throw new AssertionError(mode);
            } else if (mode.equals("bounce")) {
                if (!t.cast(t.addCardToZone("Unsummon", defender, ZoneType.Hand), defender, a -> a.getTargets().add(body))) throw new AssertionError(mode);
            }
            if (!game.getStack().isEmpty()) {
                game.getStack().resolveStack();
                t.finishSpyAction(game);
            }
            state(mode, "first", game, caster, owner, name);
            t.finishStack(game);
            state(mode, "done", game, caster, owner, name);
        }
    }
}
