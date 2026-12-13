package forge.ai;

import forge.card.CardStateName;
import forge.game.Game;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.EnumSet;
import java.util.List;

final class RoomTrace {
    private static void state(String label, Game g, Player p, Player q, Card room) {
        var open = room.getUnlockedRooms();
        int doors = (open.contains(CardStateName.LeftSplit) ? 1 : 0)
                + (open.contains(CardStateName.RightSplit) ? 2 : 0);
        long keys = p.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.getName().equals("Keys to the House")).count();
        long tokens = p.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isToken).count();
        System.out.printf("TRACE room-%s|%s|%d|%d|%d|%d|%d|%d|%d|%d|%d%n", label,
                room.getName(), room.getCMC(), doors, p.getLife(), p.getCardsIn(ZoneType.Hand).size(),
                q.getCardsIn(ZoneType.Battlefield).size(), keys, tokens, g.getStack().size(), q.getLife());
    }

    static void run(CastingTrace t) {
        for (boolean refresh : List.of(false, true)) {
            for (String mode : List.of("already-open", "one-locked", "bounce", "lethal")) {
                Game g = t.initAndCreateGame();
                Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
                p.setTeam(1); q.setTeam(0);
                p.setLife(mode.equals("lethal") ? 2 : 20, null); q.setLife(20, null);
                Card room = t.addCard(mode.equals("lethal") ? "Derelict Attic" : "Bottomless Pool", p);
                var open = EnumSet.noneOf(CardStateName.class);
                if (mode.equals("one-locked") || mode.equals("already-open")) open.add(CardStateName.LeftSplit);
                if (mode.equals("already-open")) open.add(CardStateName.RightSplit);
                room.setUnlockedRooms(open);
                if (refresh) room.updateRooms();
                t.addCard("Keys to the House", p);
                t.addCards("Island", 5, p);
                if (mode.equals("bounce")) t.addCard("Grizzly Bears", q);
                if (mode.equals("lethal")) for (int i=0; i<20; i++) t.addCardToZone("Swamp", p, ZoneType.Library);
                t.finishSpyAction(g);
                state((refresh ? "current-" : "snapshot-")+mode+"-before",g,p,q,room);
                t.playUntilStackClear(g);
                // The raw helper returns between a key resolving and the queued unlock trigger receiving priority.
                t.finishSpyAction(g);
                t.finishStack(g);
                state((refresh ? "current-" : "snapshot-")+mode+"-after",g,p,q,room);
            }
        }
        for (String scenario : List.of("Bottomless Pool", "Derelict Attic", "Glassworks", "Grand Entryway", "Grand Entryway-eerie")) {
            boolean eerie = scenario.endsWith("-eerie");
            String name = eerie ? "Grand Entryway" : scenario;
            for (var door : List.of(CardStateName.LeftSplit, CardStateName.RightSplit)) {
                Game g = t.initAndCreateGame();
                Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
                p.setTeam(1); q.setTeam(0);
                p.setLife(20, null); q.setLife(20, null);
                String land = switch(name) {
                    case "Bottomless Pool" -> "Island";
                    case "Derelict Attic" -> "Swamp";
                    case "Glassworks" -> "Mountain";
                    default -> "Plains";
                };
                t.addCards(land, 8, p);
                for (int i=0;i<8;i++) t.addCardToZone(land,p,ZoneType.Library);
                t.addCard("Grizzly Bears",p); t.addCard("Grizzly Bears",q);
                if (eerie) { t.addCard("Balemurk Leech",p); t.addCard("Balemurk Leech",q); }
                Card c=t.addCardToZone(name,p,ZoneType.Hand);
                g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
                t.finishSpyAction(g);
                String label=name+"-"+(door==CardStateName.LeftSplit?"left":"right")+(eerie?"-eerie":"");
                state(label+"-hand",g,p,q,c);
                var sa=c.getState(door).getFirstSpellAbility();
                sa.setActivatingPlayer(p);
                if (!((PlayerControllerAi)p.getController()).playWithRollback(sa,null)) throw new AssertionError(label);
                state(label+"-stack",g,p,q,g.getStack().peekAbility().getHostCard());
                g.getStack().resolveStack(); t.finishSpyAction(g);
                Card room=p.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isRoom).findFirst().orElseThrow();
                state(label+"-enters",g,p,q,room);
                t.finishStack(g);
                state(label+"-resolved",g,p,q,room);
                if (eerie) {
                    var other = door==CardStateName.LeftSplit ? CardStateName.RightSplit : CardStateName.LeftSplit;
                    var unlock = room.getUnlockAbility(other);
                    unlock.setActivatingPlayer(p);
                    if (!((PlayerControllerAi)p.getController()).playWithRollback(unlock,null)) throw new AssertionError(label+"-unlock");
                    t.finishSpyAction(g);
                    state(label+"-unlocked",g,p,q,room);
                    t.finishStack(g);
                    state(label+"-complete",g,p,q,room);
                }
            }
        }
    }
}
