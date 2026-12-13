package forge.ai.simulation;

import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.GameEntity;
import forge.game.GameEntityCounterTable;
import forge.game.card.Card;
import forge.game.card.CardDamageTable;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;

public final class SelfPreventionTrace extends SimulationTest {
    private void cast(Player player, String name, GameEntity target) {
        var spell = addCardToZone(name, player, ZoneType.Hand).getFirstSpellAbility();
        spell.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(spell, ability -> {
            var targeting = ability;
            while (!targeting.usesTargeting() && targeting.getSubAbility() != null) {
                targeting = targeting.getSubAbility();
            }
            targeting.getTargets().add(target);
        })) {
            throw new AssertionError("Could not cast " + name);
        }
        Game game = player.getGame();
        game.getStack().resolveStack();
        game.getAction().checkStateEffects(true);
    }

    private void run() {
        for (String mode : new String[]{"at-limit", "over-limit", "unpreventable"}) {
            Game game = initAndCreateGame();
            Player actor = game.getPlayers().get(1), defender = game.getPlayers().get(0);
            actor.setTeam(1);
            defender.setTeam(0);
            actor.setLife(20, null);
            defender.setLife(20, null);
            addCards("Mountain", 5, actor);
            Card target = addCard("Callous Giant", defender);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
            if (mode.equals("unpreventable")) cast(actor, "Skullcrack", defender);
            cast(actor, mode.equals("over-limit") ? "Flame Slash" : "Lightning Bolt", target);
            if (mode.equals("at-limit")) cast(actor, "Lightning Bolt", target);
            String marked = defender.getCardsIn(ZoneType.Battlefield).contains(target)
                    ? Integer.toString(target.getDamage()) : "dead";
            System.out.printf("TRACE self-prevention|%s|%d|%s%n", mode, defender.getLife(), marked);
        }
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().get(1), defender = game.getPlayers().get(0);
        actor.setTeam(1);
        defender.setTeam(0);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
        addCards("Mountain", 3, actor);
        Card attacker = addCard("Grizzly Bears", actor);
        Card target = addCard("Diamond Weapon", defender);
        var damage = new CardDamageTable();
        damage.put(attacker, target, 2);
        game.getAction().dealDamage(true, damage, new CardDamageTable(), new GameEntityCounterTable(), null);
        System.out.printf("TRACE self-prevention|diamond-combat|%d%n", target.getDamage());
        cast(actor, "Lightning Bolt", target);
        System.out.printf("TRACE self-prevention|diamond-spell|%d%n", target.getDamage());
    }

    public static void main(String[] args) {
        try {
            var trace = new SelfPreventionTrace();
            trace.initializeModel();
            trace.run();
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
        System.exit(0);
    }
}
