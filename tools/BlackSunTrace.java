package forge.ai;

import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.keyword.Keyword;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

final class BlackSunTrace {
    private static String board(Player player) {
        var names = new ArrayList<String>();
        for (Card c : player.getCreaturesInPlay()) {
            names.add(c.getName() + "/" + c.getNetPower() + "/" + c.getNetToughness()
                    + "/" + c.hasKeyword(Keyword.INDESTRUCTIBLE) + "/" + c.hasKeyword(Keyword.FLYING)
                    + "/" + c.isTapped() + "/" + c.getSpellAbilities().stream().anyMatch(a -> a.getApi() == ApiType.Regenerate));
        }
        Collections.sort(names);
        return String.join(",", names);
    }
    private static void trace(String mode, String step, Game game, Player p, Player q) {
        var dead = new ArrayList<String>();
        for (Player player : List.of(p,q)) for (Card c : player.getCardsIn(ZoneType.Graveyard)) dead.add(c.getName());
        Collections.sort(dead);
        System.out.printf("TRACE black-sun-%s-%s|%s|%s|%s|%d%n",mode, step, board(p), board(q),
                String.join(",",dead), game.getStack().size());
    }
    static void run(CastingTrace t) {
        for (String mode : new String[]{"x0","x2","x3","x6","regen","counter"}) {
            Game game=t.initAndCreateGame();
            Player p=game.getPlayers().get(1), q=game.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            t.addCards("Swamp",8,p); t.addCards("Island",2,q); t.addCard("Forest",q);
            t.addCard("Grizzly Bears",p); t.addCard("Ornithopter",p);
            t.addCard("Darksteel Myr",q); t.addCard("Endless Cockroaches",q); t.addCard("Air Elemental",q);
            Card boa=t.addCard("River Boa",q);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1,p); t.finishSpyAction(game);
            int x = mode.startsWith("x") ? Integer.parseInt(mode.substring(1)) : 3;
            Card sun=t.addCardToZone("Day of Black Sun",p,ZoneType.Hand);
            sun.getFirstSpellAbility().setXManaCostPaid(x);
            if (!t.cast(sun,p,a -> a.setXManaCostPaid(x))) throw new AssertionError(mode);
            trace(mode,"cast",game,p,q);
            if (mode.equals("regen")) {
                var regen = boa.getSpellAbilities().stream().filter(a -> a.getApi()==ApiType.Regenerate).findFirst().orElseThrow();
                regen.setActivatingPlayer(q);
                if (!((PlayerControllerAi)q.getController()).playWithRollback(regen,null)) throw new AssertionError(mode);
                game.getStack().resolveStack(); t.finishSpyAction(game);
            }
            if (mode.equals("counter")) {
                var target=game.getStack().peekAbility();
                if (!t.cast(t.addCardToZone("Counterspell",q,ZoneType.Hand),q,a -> a.getTargets().add(target))) throw new AssertionError(mode);
            }
            game.getStack().resolveStack(); t.finishSpyAction(game);
            trace(mode,"resolved",game,p,q);
            t.finishStack(game);
            if (mode.equals("regen")) {
                game.getEndOfTurn().executeUntil();
                t.finishSpyAction(game);
                System.out.printf("TRACE black-sun-regen-expired|%b%n", boa.getSpellAbilities().stream().anyMatch(a -> a.getApi() == ApiType.Regenerate));
            }
        }
    }
}
