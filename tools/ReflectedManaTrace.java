package forge.ai;

import forge.card.MagicColor;
import forge.game.card.Card;
import forge.game.card.CardUtil;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;

final class ReflectedManaTrace {
    private static void trace(String mode, String step, Card host) {
        var ability = host.getManaAbilities().get(0);
        ability.setActivatingPlayer(host.getController());
        var options = new ArrayList<String>();
        if (ability.getManaPart().isComboMana()) {
            options.addAll(List.of(ability.getManaPart().getComboColors(ability).split(" ")));
        } else {
            for (String color : CardUtil.getReflectableManaColors(ability)) options.add(MagicColor.toShortString(color));
        }
        StringBuilder available = new StringBuilder();
        for (String symbol : List.of("W","U","B","R","G","C")) if (options.contains(symbol)) available.append(symbol);
        System.out.printf("TRACE reflected-%s-%s|%s%n", mode, step, available);
    }

    static void run(CastingTrace t, Path fixtures) throws Exception {
        for (String line : Files.readAllLines(fixtures)) {
            String[] fields = line.split("\t");
            var g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            p.setLife(20,null); q.setLife(20,null);
            if (!fields[2].equals("-")) {
                Card leader = t.addCardToZone(fields[2], p, ZoneType.Command);
                leader.setCommander(true);
                p.addCommander(leader);
            }
            Card source = t.addCard(fields[1],p);
            var others = new ArrayList<Card>();
            for (int i = 3; i <= 4; i++) {
                if (!fields[i].equals("-")) {
                    for (String name : fields[i].split(";")) others.add(t.addCard(name, i == 3 ? p : q));
                }
            }
            t.finishSpyAction(g);
            trace(fields[0], "board", source);
            for (int i = 0; i < others.size(); i++) {
                g.getAction().moveToHand(others.get(i), null);
                t.finishSpyAction(g);
                trace(fields[0], "remove-"+i, source);
            }
        }
    }
}
