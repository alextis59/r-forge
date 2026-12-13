package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.keyword.Keyword;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.List;

final class TemurCopyTrace {
    private static void trace(String mode, String step, Game game, Player p) {
        var board = p.getCardsIn(ZoneType.Battlefield);
        long tokens = board.stream().filter(Card::isToken).count();
        long hasty = board.stream().filter(c -> c.isToken() && c.hasKeyword(Keyword.HASTE)).count();
        long tapped = board.stream().filter(c -> c.isLand() && c.isTapped()).count();
        System.out.printf("TRACE temur-copy-%s-%s|%d|%d|%d|%d|%d%n",
                mode, step, game.getStack().size(), tapped, tokens, hasty, p.getCardsIn(ZoneType.Hand).size());
    }

    static void run(CastingTrace t) {
        for (String mode : List.of("zero", "two", "discount", "doubled", "lost", "artifact", "draw", "trailblazer", "stifle")) {
            Game game = t.initAndCreateGame();
            Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            p.setLife(20, null); q.setLife(20, null);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
            t.addCards("Mountain", 5, p);
            t.addCard("Island", q);
            for (int i = 0; i < 10; i++) t.addCardToZone("Forest", p, ZoneType.Library);
            if (mode.equals("discount")) t.addCard("Temur Battlecrier", p);
            if (mode.equals("doubled")) t.addCard("Doubling Season", p);
            String name = mode.equals("artifact") ? "Bonesplitter" : mode.equals("draw") ? "Elvish Visionary" : mode.equals("trailblazer") ? "Outcaster Trailblazer" : "Colossal Dreadmaw";
            Card target = t.addCard(name, p);
            Card onslaught = t.addCardToZone("Devastating Onslaught", p, ZoneType.Hand);
            int x = mode.equals("zero") ? 0 : 2;
            onslaught.getFirstSpellAbility().setXManaCostPaid(x);
            if (!t.cast(onslaught, p, a -> { a.setXManaCostPaid(x); a.resetTargets(); a.getTargets().add(target); }))
                throw new AssertionError("casting Onslaught " + mode);
            trace(mode, "paid", game, p);
            if (mode.equals("lost")) game.getAction().moveToHand(target, null);
            game.getStack().resolveStack(); t.finishSpyAction(game);
            trace(mode, "resolved", game, p);
            t.finishStack(game);
            if (!game.getPhaseHandler().devAdvanceToPhase(PhaseType.END_OF_TURN, () -> t.finishStack(game)))
                throw new AssertionError("end step");
            t.finishSpyAction(game);
            trace(mode, "end", game, p);
            if (mode.equals("stifle")) {
                var trigger = game.getStack().peekAbility();
                if (!t.cast(t.addCardToZone("Stifle", q, ZoneType.Hand), q, a -> a.getTargets().add(trigger)))
                    throw new AssertionError("Stifle");
            }
            t.finishStack(game);
            trace(mode, "settled", game, p);
            if (mode.equals("stifle")) {
                if (!game.getPhaseHandler().devAdvanceToPhase(PhaseType.CLEANUP, () -> t.finishStack(game)))
                    throw new AssertionError("cleanup");
                trace(mode, "cleanup", game, p);
            }
        }
        cryptoplasm(t);
        graveyard(t);
    }

    private static void cryptoplasm(CastingTrace t) {
        for (String mode : List.of("trap", "mixed", "safe", "lost", "stifled", "ours", "again")) {
            Game game = t.initAndCreateGame();
            Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            p.setLife(20, null); q.setLife(20, null);
            t.addCards("Island", 5, p); t.addCard("Island", q);
            if (mode.equals("ours")) t.addCards("Swamp", 3, p);
            if (List.of("trap", "mixed", "ours").contains(mode)) {
                t.addCard("Nightmare", q);
                t.addCards("Swamp", 8, q);
            }
            if (!mode.equals("trap") && !mode.equals("ours")) t.addCard("Serra Angel", q);
            if (mode.equals("safe")) t.addCard("Grizzly Bears", q);
            Card source = t.addCard("Cryptoplasm", p);
            source.setSickness(false);
            for (Player side : List.of(p,q))
                for (int i=0; i<10; i++) t.addCardToZone("Island", side, ZoneType.Library);
            game.getPhaseHandler().devModeSet(PhaseType.END_OF_TURN,q);
            for (int turn=0; turn<(mode.equals("again")?2:1); turn++) {
                if (turn == 1) {
                    t.addCard("Serra Avatar", q);
                    game.getPhaseHandler().devModeSet(PhaseType.END_OF_TURN,q);
                }
                if (!game.getPhaseHandler().devAdvanceThroughTurnEnd(PhaseType.UPKEEP, () -> t.finishStack(game)))
                    throw new AssertionError("upkeep");
                t.finishSpyAction(game);
                var trigger = game.getStack().peekAbility();
                String target = trigger == null || trigger.getTargetCard() == null ? "-" : trigger.getTargetCard().getName();
                System.out.printf("TRACE cryptoplasm-%s-%d-upkeep|%d|%s%n", mode,turn,game.getStack().size(),target);
                if (mode.equals("lost")) game.getAction().moveToHand(trigger.getTargetCard(),null);
                if (mode.equals("stifled") && !t.cast(t.addCardToZone("Stifle",q,ZoneType.Hand),q,a->a.getTargets().add(trigger)))
                    throw new AssertionError("Stifle");
                t.finishStack(game);
                System.out.printf("TRACE cryptoplasm-%s-%d-resolved|%s|%d|%d%n",mode,turn,
                    source.getName(),source.getNetPower(),source.getNetToughness());
            }
        }
    }
    private static void graveyard(CastingTrace t) {
        for (String mode : List.of("shuffle", "stifled", "exiled", "second-visit", "replacement")) {
            Game game = t.initAndCreateGame();
            Player p = game.getPlayers().get(1), q = game.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            p.setLife(20, null); q.setLife(20, null);
            t.addCard("Island", q);
            if (mode.equals("replacement")) t.addCard("Rest in Peace", q);
            Card avatar = t.addCard("Serra Avatar", p);
            t.addCardToZone("Forest",p,ZoneType.Library);
            t.addCardToZone("Grizzly Bears",p,ZoneType.Graveyard);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN2,p);
            avatar = game.getAction().moveToGraveyard(avatar,null);
            t.finishSpyAction(game);
            for (String step : List.of("first","response","settled")) {
                if (step.equals("response")) {
                    if (mode.equals("exiled")) game.getAction().exile(avatar,null,forge.game.ability.AbilityKey.newMap());
                    if (mode.equals("second-visit")) {
                        avatar = game.getAction().moveToPlay(avatar,p,null,forge.game.ability.AbilityKey.newMap());
                        game.getAction().moveToGraveyard(avatar,null);
                    }
                    if (mode.equals("stifled") || mode.equals("second-visit")) {
                        t.finishSpyAction(game);
                        var trigger = game.getStack().peekAbility();
                        if (!t.cast(t.addCardToZone("Stifle",q,ZoneType.Hand),q,a->a.getTargets().add(trigger)))
                            throw new AssertionError(mode);
                    }
                }
                if (step.equals("settled")) t.finishStack(game);
                System.out.printf("TRACE serra-avatar-%s-%s|%d|%d|%d|%d%n",mode,step,game.getStack().size(),
                    p.getCardsIn(ZoneType.Library).size(),p.getCardsIn(ZoneType.Graveyard).size(),p.getCardsIn(ZoneType.Exile).size());
            }
        }
    }

}
