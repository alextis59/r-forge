package forge.ai;

import forge.game.Game;
import forge.game.phase.PhaseType;
import forge.game.card.Card;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;

final class CardValidityTrace {
    static void run(CastingTrace t, Path fixture) throws Exception {
        Game game = t.initAndCreateGame();
        Player p = game.getPlayers().get(0);
        List<Card> subjects = List.of(t.addCard("Grizzly Bears", p), t.addCard("Serra Angel", p),
                t.addCard("Forest", p), t.addCard("Jace Beleren", p),
                t.addCardToZone("Grizzly Bears", p, ZoneType.Hand));
        List<String> restrictions = Files.readAllLines(fixture).stream()
                .map(line -> line.split("\t", 2)[0]).toList();
        for (int round = 0; round < 3; round++) {
            if (round == 2) {
                for (int i = 0; i < 9000; i++) {
                    if (subjects.get(0).isValid("NotAType" + i + ".Green", p, subjects.get(0), null)) {
                        throw new AssertionError("unexpected valid type " + i);
                    }
                }
            }
            for (String restriction : restrictions) {
                StringBuilder row = new StringBuilder();
                for (Card subject : subjects) {
                    row.append(subject.isValid(restriction, p, subject, null) ? '1' : '0');
                }
                System.out.printf("TRACE validity-%d|%s|%s%n", round, restriction, row);
            }
        }
        for (String line : Files.readAllLines(fixture.resolveSibling("entry-library-tutors.tsv"))) {
            String[] fields = line.split("\t");
            Game g = t.initAndCreateGame();
            Player caster = g.getPlayers().get(0), opponent = g.getPlayers().get(1);
            caster.setTeam(0);
            opponent.setTeam(1);
            t.addCards(fields[2], Integer.parseInt(fields[3]), caster);
            t.addCard("Island", opponent);
            for (String name : fields[4].split(";")) t.addCardToZone(name, caster, ZoneType.Library);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN2, caster);
            t.finishSpyAction(g);
            if (!t.cast(t.addCardToZone(fields[1], caster, ZoneType.Hand), caster, null)) {
                throw new AssertionError(fields[0]);
            }
            g.getStack().resolveStack();
            t.finishSpyAction(g);
            int pending = g.getStack().size();
            if (fields[0].equals("stifle")) {
                var top = g.getStack().peekAbility();
                if (!t.cast(t.addCardToZone("Stifle", opponent, ZoneType.Hand), opponent,
                        sa -> sa.getTargets().add(top))) throw new AssertionError("casting Stifle");
            } else if (fields[0].equals("source-left")) {
                Card host = caster.getCardsIn(ZoneType.Battlefield).stream()
                        .filter(c -> c.getName().equals(fields[1])).findFirst().orElseThrow();
                g.getAction().moveToHand(host, null);
            }
            t.finishStack(g);
            var library = caster.getCardsIn(ZoneType.Library);
            System.out.printf("TRACE tutor-entry-%s|%d|%d|%s|%d|%d%n", fields[0], pending, g.getStack().size(),
                    library.getFirst().getName(), library.size(), caster.getCardsIn(ZoneType.Hand).size());
        }
    }
}
