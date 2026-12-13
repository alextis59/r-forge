package forge.ai;

import forge.game.Game;
import forge.game.GameStage;
import forge.game.ability.AbilityUtils;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.List;

final class KarnRestartTrace {
    private static void trace(String mode, String step, Game game, Player p, Player q, String name) {
        StringBuilder locations = new StringBuilder();
        for (Player who : List.of(p,q)) {
            for (ZoneType zone : List.of(ZoneType.Hand, ZoneType.Battlefield, ZoneType.Exile, ZoneType.Graveyard, ZoneType.Library)) {
                if (locations.length() > 0) locations.append(',');
                locations.append(who.getCardsIn(zone).stream().filter(c -> c.getName().equals(name)).count());
            }
        }
        System.out.printf("TRACE karn-%s-%s|%s|%d/%d|%b|%b%n", mode, step, locations, p.getLife(), q.getLife(),
            game.getAge() == GameStage.RestartedByKarn, game.getPhaseHandler().getPlayerTurn() == p);
    }
    static long benchmark(CastingTrace t) {
        Game game = t.initAndCreateGame();
        Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
        p.setTeam(1); q.setTeam(0);
        p.setStartingLife(20); q.setStartingLife(20);
        p.setLife(7,null); q.setLife(12,null);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
        for (int i=0; i<10; i++) {
            t.addCardToZone("Plains",p,ZoneType.Library);
            t.addCardToZone("Plains",q,ZoneType.Library);
        }
        Card karn = t.addCard("Karn Liberated",p);
        Card bear = t.addCard("Grizzly Bears",q);
        var exile = karn.getSpellAbilities().stream().filter(sa -> "Battlefield".equals(sa.getParam("Origin"))).findFirst().orElseThrow();
        exile.setActivatingPlayer(p);
        exile.getTargets().add(bear);
        AbilityUtils.resolve(exile);
        var restart = karn.getSpellAbilities().stream().filter(sa -> sa.getApi() == ApiType.RestartGame).findFirst().orElseThrow();
        restart.setActivatingPlayer(p);
        long start = System.nanoTime();
        AbilityUtils.resolve(restart);
        game.getAction().checkStaticAbilities();
        long elapsed = System.nanoTime() - start;
        if (game.getAge() != GameStage.RestartedByKarn || p.getLife() != 20 || q.getLife() != 20
            || p.getCardsIn(ZoneType.Library).size() != 11 || q.getCardsIn(ZoneType.Library).size() != 10
            || !q.getCardsIn(ZoneType.Exile).isEmpty() || p.getCreaturesInPlay().size() != 1
            || p.getCreaturesInPlay().get(0).getOwner() != q || !p.getCreaturesInPlay().get(0).getName().equals("Grizzly Bears")) {
            throw new AssertionError("incorrect restart");
        }
        return elapsed;
    }
    static void run(CastingTrace t) {
        for (String mode : List.of("permanent", "hand-land", "hand-aura", "hand-spell", "unlinked", "new-karn", "stifle", "opponent-start")) {
            Game game = t.initAndCreateGame();
            Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            p.setStartingLife(20); q.setStartingLife(20);
            p.setLife(7,null); q.setLife(12,null);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, mode.equals("opponent-start") ? q : p);
            for (int i=0; i<10; i++) {
                t.addCardToZone("Plains", p, ZoneType.Library); t.addCardToZone("Plains", q, ZoneType.Library);
            }
            t.addCards("Island",2,q);
            Card karn = t.addCard("Karn Liberated",p);
            String name = switch (mode) {
                case "hand-land" -> "Mountain";
                case "hand-aura" -> "Lifelink";
                case "hand-spell" -> "Shock";
                default -> "Grizzly Bears";
            };
            if (mode.equals("unlinked")) {
                t.addCardToZone(name,q,ZoneType.Exile);
            } else if (mode.startsWith("hand-")) {
                t.addCardToZone(name,q,ZoneType.Hand);
                var discard = karn.getSpellAbilities().stream().filter(sa -> "Hand".equals(sa.getParam("Origin"))).findFirst().orElseThrow();
                discard.setActivatingPlayer(p);
                discard.getTargets().add(q);
                AbilityUtils.resolve(discard);
            } else {
                var target = t.addCard(name,q);
                var exile = karn.getSpellAbilities().stream().filter(sa -> "Battlefield".equals(sa.getParam("Origin"))).findFirst().orElseThrow();
                exile.setActivatingPlayer(p);
                exile.getTargets().add(target);
                AbilityUtils.resolve(exile);
            }
            t.finishSpyAction(game);
            trace(mode, "exile", game,p,q,name);
            if (mode.equals("new-karn")) {
                game.getAction().moveToHand(karn,null);
                karn = game.getAction().moveToPlay(p.getCardsIn(ZoneType.Hand).stream().filter(c -> c.getName().equals("Karn Liberated")).findFirst().orElseThrow(),p,null,null);
            }
            var restart = karn.getSpellAbilities().stream().filter(sa -> sa.getApi() == ApiType.RestartGame).findFirst().orElseThrow();
            restart.setActivatingPlayer(p);
            if (mode.equals("stifle")) {
                game.getStack().add(restart);
                if (!t.cast(t.addCardToZone("Stifle",q,ZoneType.Hand),q,sa -> sa.getTargets().add(game.getStack().peekAbility()))) throw new AssertionError(mode);
                t.finishStack(game);
            } else {
                AbilityUtils.resolve(restart);
                game.getAction().checkStaticAbilities();
            }
            trace(mode, "done", game,p,q,name);
        }
    }
}
