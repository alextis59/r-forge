package forge.ai;

import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.zone.ZoneType;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;

final class DestructionSpellTrace {
    private static void compareRestrictions(CastingTrace t, Path fixtures) throws Exception {
        var g = t.initAndCreateGame();
        var attacker = g.getPlayers().get(0);
        var defender = g.getPlayers().get(1);
        attacker.setTeam(0);
        defender.setTeam(1);
        var source = t.addCardToZone("Murder", defender, ZoneType.Hand);
        var subjects = new ArrayList<Card>();
        var attackers = new ArrayList<Card>();
        for (String line : Files.readAllLines(fixtures.resolve("destruction-subjects.tsv"))) {
            var fields = line.split("\t");
            var body = t.addCard(fields[0], attacker);
            subjects.add(body);
            if (body.getName().equals("Jace Beleren")) body.setCounters(forge.game.card.CounterEnumType.LOYALTY, 3);
            body.setTapped(fields[1].equals("tapped"));
            if (fields[1].equals("attack")) attackers.add(body);
        }
        var filters = Files.readAllLines(fixtures.resolve("destruction-restrictions.txt"));
        for (String phase : List.of("main", "combat")) {
            if (phase.equals("combat")) {
                g.getPhaseHandler().devModeSet(PhaseType.COMBAT_DECLARE_ATTACKERS, attacker);
                var combat = new forge.game.combat.Combat(attacker);
                g.getPhaseHandler().setCombat(combat);
                for (Card body : attackers) {
                    combat.addAttacker(body, defender);
                    if (!body.hasKeyword(forge.game.keyword.Keyword.VIGILANCE)) body.setTapped(true);
                }
            } else {
                g.getPhaseHandler().devModeSet(PhaseType.MAIN1, attacker);
            }
            for (String restriction : filters) {
                var eligible = new StringBuilder();
                String[] alternatives = restriction.split(",");
                for (Card body : subjects) {
                    eligible.append(body.isValid(alternatives, defender, source, null) ? '1' : '0');
                }
                System.out.printf("TRACE destroy-filter-%s|%s|%s%n", phase, restriction, eligible);
            }
        }
    }

    static void run(CastingTrace t, Path fixture) throws Exception {
        compareRestrictions(t, fixture.getParent());
        var names = List.of("Grizzly Bears", "Serra Angel", "River Boa", "Black Knight",
                "Juggernaut", "Forest", "Jace Beleren", "Underworld Dreams", "Sol Ring", "Isamaru, Hound of Konda");
        for (String line : Files.readAllLines(fixture)) {
            String[] fields = line.split("\t");
            var g = t.initAndCreateGame();
            var caster = g.getPlayers().get(0);
            var opponent = g.getPlayers().get(1);
            caster.setTeam(0);
            opponent.setTeam(1);
            for (String land : List.of("Plains","Forest","Swamp")) t.addCards(land, 4, caster);
            var targets = new ArrayList<Card>();
            for (String name : names) targets.add(t.addCard(name, opponent));
            targets.get(6).setCounters(forge.game.card.CounterEnumType.LOYALTY, 3);
            targets.get(1).setTapped(true);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN2, caster);
            t.finishSpyAction(g);
            if (!opponent.getCardsIn(ZoneType.Battlefield).containsAll(targets)) {
                throw new AssertionError("a fixture permanent left before the cast");
            }
            var spell = t.addCardToZone(fields[1], caster, ZoneType.Hand);
            var ability = spell.getFirstSpellAbility();
            ability.setActivatingPlayer(caster);
            var legal = new StringBuilder();
            for (var body : targets) legal.append(ability.canTarget(body) ? '1' : '0');
            var target = targets.get(names.indexOf(fields[2]));
            if (!ability.canTarget(target)) throw new AssertionError("illegal target " + fields[2]);
            if (!t.cast(spell, caster, sa -> sa.getTargets().add(target))) throw new AssertionError(fields[0]);
            switch (fields[0]) {
                case "untap" -> target.setTapped(false);
                case "tap" -> target.setTapped(true);
                case "grow" -> {
                    var pump = t.addCardToZone("Giant Growth", opponent, ZoneType.Hand);
                    if (!t.cast(pump, opponent, sa -> sa.getTargets().add(target))) throw new AssertionError("pump");
                }
                case "regenerate", "no-regen" -> {
                    var shield = target.getSpellAbilities().stream().filter(sa -> sa.getApi() == forge.game.ability.ApiType.Regenerate)
                            .findFirst().orElseThrow();
                    shield.setActivatingPlayer(opponent);
                    if (!((PlayerControllerAi)opponent.getController()).playWithRollback(shield, null)) throw new AssertionError("shield");
                }
            }
            t.finishStack(g);
            var survivor = opponent.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.getName().equals(fields[2])).findFirst();
            String zone = survivor.isPresent() ? (survivor.get().isTapped() ? "tapped" : "untapped") :
                    opponent.getCardsIn(ZoneType.Graveyard).stream().anyMatch(c -> c.getName().equals(fields[2])) ? "graveyard" : "missing";
            System.out.printf("TRACE destroy-spell-%s|%s|%s|%d%n", fields[0], legal, zone, g.getStack().size());
        }
    }
}
