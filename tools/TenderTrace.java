package forge.ai;

import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.ArrayList;
import java.util.List;

final class TenderTrace {
    private static void trace(String mode, String step, Game g, Player p) {
        List<String> board = new ArrayList<>(), mana = new ArrayList<>();
        for (Card c : p.getCardsIn(ZoneType.Battlefield)) {
            if (c.isPhasedOut()) continue;
            String stats = c.isCreature() ? c.getNetPower() + "/" + c.getNetToughness() : "-";
            board.add(c.getName() + "/" + c.isTapped() + "/" + stats);
        }
        board.sort(String::compareTo);
        for (int bit : List.of(1,2,4,8,16,32)) {
            mana.add(Integer.toString(p.getManaPool().getAmountOfColor((byte)bit)));
        }
        System.out.printf("TRACE tender-%s-%s|%d|%s|%s%n", mode, step, g.getStack().size(),
                String.join(",", board), String.join(",", mana));
    }

    private static void activate(Card c, Player p, ApiType api) {
        var ability = c.getSpellAbilities().stream().filter(sa -> sa.getApi() == api).findFirst().orElseThrow();
        ability.setActivatingPlayer(p);
        if (!((PlayerControllerAi)p.getController()).playWithRollback(ability, sa -> {})) throw new AssertionError(api);
    }

    static void run(CastingTrace t) {
        for (String mode : List.of("untap", "remove-aura", "remove-subject", "stifle", "elder")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0); p.setLife(20,null); q.setLife(20,null);
            boolean elder = mode.equals("elder");
            Card producer = t.addCard(elder ? "Faeburrow Elder" : "Bloom Tender", p);
            producer.setSickness(false);
            t.addCard("Raging Goblin", q);
            t.addCard("Island", q);
            Card aura = null, blue = null;
            if (elder) blue = t.addCard("Merfolk of the Pearl Trident", p);
            else {
                aura = t.addCard("Freed from the Real", p);
                aura.attachToEntity(producer, null);
            }
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p); t.finishSpyAction(g);
            trace(mode, "start", g, p);
            if (elder) {
                g.getAction().moveToHand(blue,null); t.finishSpyAction(g); trace(mode,"lost-blue",g,p);
            }
            activate(producer,p,ApiType.Mana); t.finishSpyAction(g); trace(mode,"mana",g,p);
            if (elder) continue;
            activate(aura,p,ApiType.Untap); t.finishSpyAction(g); trace(mode,"paid",g,p);
            if (mode.equals("remove-aura")) g.getAction().moveToHand(aura,null);
            if (mode.equals("remove-subject")) g.getAction().moveToHand(producer,null);
            if (mode.equals("stifle")) {
                var top=g.getStack().peekAbility();
                if (!t.cast(t.addCardToZone("Stifle",q,ZoneType.Hand),q,sa -> sa.getTargets().add(top))) throw new AssertionError(mode);
            }
            t.finishSpyAction(g); t.finishStack(g); trace(mode,"resolved",g,p);
            if (mode.equals("untap")) {
                activate(producer,p,ApiType.Mana); t.finishSpyAction(g); trace(mode,"second-mana",g,p);
                activate(aura,p,ApiType.Tap); t.finishStack(g); trace(mode,"tap-done",g,p);
            }
        }
    }
}
