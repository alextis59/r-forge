package forge.ai;

import forge.game.Game;
import forge.game.ability.AbilityKey;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;
import java.util.stream.StreamSupport;

final class GraveyardSpellCopyTrace {
    private static String name(Card c) {
        return c.getName() + (c.isToken() ? "*" : "");
    }

    private static String zone(Player p, ZoneType z) {
        return String.join(",", p.getCardsIn(z).stream().filter(c -> !c.isLand())
                .map(GraveyardSpellCopyTrace::name).sorted().toList());
    }

    private static void state(String mode, String step, Game game, Player p, Player q) {
        var stack = StreamSupport.stream(game.getStack().spliterator(), false)
                .map(i -> i.getSpellAbility()).filter(SpellAbility::isSpell).map(a -> name(a.getHostCard())).toList();
        System.out.printf("TRACE uldaros-%s-%s|%d|%s|%s|%s|%s|%d%n", mode, step, game.getStack().size(),
                String.join(",", stack), zone(p, ZoneType.Graveyard), zone(p, ZoneType.Exile),
                zone(p, ZoneType.Battlefield), q.getLife());
    }

    static void run(CastingTrace t) {
        for (String mode : List.of("default", "ordinary", "six", "seven", "lost", "stifle", "bounce", "reanimate")) {
            Game game = t.initAndCreateGame();
            Player caster = game.getPlayers().get(1), defender = game.getPlayers().get(0);
            caster.setTeam(1);
            defender.setTeam(0);
            caster.setLife(20, null);
            defender.setLife(20, null);
            t.addCards("Swamp", 5, caster);
            t.addCard("Island", caster);
            t.addCards("Island", 2, defender);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, caster);
            for (int i = 0; i < 8; i++) t.addCardToZone("Plains", caster, ZoneType.Library);
            t.addCardToZone("Mountain", caster, ZoneType.Graveyard);
            t.addCardToZone("Llanowar Elves", defender, ZoneType.Graveyard);
            String name = switch (mode) {
                case "six" -> "Air Elemental";
                case "seven" -> "Craw Wurm";
                default -> "Grizzly Bears";
            };
            var creature = t.addCardToZone(name, caster, ZoneType.Graveyard);
            var instant = t.addCardToZone("Shock", caster, ZoneType.Graveyard);
            if (mode.equals("reanimate")) {
                var body = t.addCardToZone("Uldaros Theorix", caster, ZoneType.Graveyard);
                if (!t.cast(t.addCardToZone("Reanimate", caster, ZoneType.Hand), caster, a -> a.getTargets().add(body))) {
                    throw new AssertionError(mode);
                }
            } else if (!t.cast(t.addCardToZone("Uldaros Theorix", caster, ZoneType.Hand), caster, null)) {
                throw new AssertionError(mode);
            }
            game.getStack().resolveStack();
            t.finishSpyAction(game);
            state(mode, "entered", game, caster, defender);
            if (!mode.equals("default") && !game.getStack().isEmpty()) {
                var root = game.getStack().iterator().next().getSpellAbility();
                for (SpellAbility ability = root; ability != null; ability = ability.getSubAbility()) {
                    if (!ability.usesTargeting()) continue;
                    String valid = ability.getTargetRestrictions().getValidTgts()[0];
                    if (valid.startsWith("Creature.")) ability.getTargets().add(creature);
                    if (valid.startsWith("Instant.")) ability.getTargets().add(instant);
                }
            }
            if (mode.equals("stifle") || mode.equals("bounce")) {
                var trigger = game.getStack().peekAbility();
                var body = caster.getCreaturesInPlay().getFirst();
                if (!t.cast(t.addCardToZone(mode.equals("stifle") ? "Stifle" : "Unsummon", defender, ZoneType.Hand),
                        defender, a -> {
                            if (mode.equals("stifle")) a.getTargets().add(trigger);
                            else a.getTargets().add(body);
                        })) throw new AssertionError(mode);
                game.getStack().resolveStack();
                t.finishSpyAction(game);
            }
            if (mode.equals("lost")) game.getAction().exile(creature, null, AbilityKey.newMap());
            if (!game.getStack().isEmpty()) {
                game.getStack().resolveStack();
                t.finishSpyAction(game);
            }
            state(mode, "copies", game, caster, defender);
            t.finishStack(game);
            state(mode, "done", game, caster, defender);
        }
    }
}
