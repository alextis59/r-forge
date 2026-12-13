package forge.ai.simulation;

import forge.ai.ComputerUtil;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.GameEntity;
import forge.game.GameStage;
import forge.game.ability.AbilityKey;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.replacement.ReplacementEffect;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;

import java.util.List;

/** Compare original printed draw triggers and their stack resolutions. */
public final class DrawTriggersTrace extends SimulationTest {
    private static final String BOWMASTERS = "Orcish Bowmasters";

    private Game fixture() {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().getFirst();
        actor.setTeam(0);
        game.getPlayers().getLast().setTeam(1);
        game.setStartingPlayer(actor);
        game.setAge(GameStage.Play);
        for (Player player : game.getPlayers()) {
            player.setLife(20, null);
            for (int i = 0; i < 10; i++) addCardToZone("Forest", player, ZoneType.Library);
        }
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor, 1);
        return game;
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        game.getStack().addAllTriggeredAbilitiesToStack();
    }

    private static void resolve(Game game) {
        while (!game.getStack().isEmpty()) {
            game.getStack().resolveStack();
            finish(game);
        }
    }

    private Card enter(Player player, String name) {
        Game game = player.getGame();
        Card host = game.getAction().moveToPlay(addCardToZone(name, player, ZoneType.Hand), null, AbilityKey.newMap());
        finish(game);
        return host;
    }

    private static void draw(Player player, int cards) {
        player.drawCards(cards);
        finish(player.getGame());
    }

    private static void chooseDamageTarget(Player player, GameEntity target, Runnable action) {
        Game game = player.getGame();
        player.runWithController(action, new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
            @Override
            public void orderAndPlaySimultaneousSa(List<SpellAbility> abilities) {
                for (SpellAbility ability : abilities) {
                    if (ability.getApi() == ApiType.DealDamage && ability.usesTargeting()) {
                        ability.setActivatingPlayer(player);
                        ability.resetTargets();
                        if (!ability.canTarget(target)) throw new AssertionError("Illegal damage target " + target);
                        ability.getTargets().add(target);
                        if (!ComputerUtil.playStack(ability, player, game)) throw new AssertionError("Missing damage trigger");
                    } else {
                        super.orderAndPlaySimultaneousSa(List.of(ability));
                    }
                }
            }
        });
    }

    private static Card army(Player player) {
        return player.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.getType().hasSubtype("Army")).findFirst().orElse(null);
    }

    private static int counters(Card army) {
        if (army == null || !army.getType().hasSubtype("Orc")) throw new AssertionError("Missing Orc Army");
        return army.getCounters(CounterEnumType.P1P1);
    }

    private void entry() {
        Game game = fixture();
        Player actor = game.getPlayers().getFirst(), other = game.getPlayers().getLast();
        addCards("Swamp", 2, actor);
        game.getPhaseHandler().devModeSet(PhaseType.UPKEEP, other, 1);
        SpellAbility spell = addCardToZone(BOWMASTERS, actor, ZoneType.Hand).getFirstSpellAbility();
        spell.setActivatingPlayer(actor);
        game.getPhaseHandler().setPriority(actor);
        if (!ComputerUtil.playStack(spell, actor, game)) throw new AssertionError("Could not cast Bowmasters");
        chooseDamageTarget(actor, other, () -> resolve(game));
        System.out.printf("TRACE draw-triggers|entry|%d|%d%n", other.getLife(), counters(army(actor)));
    }

    private void drawStep(boolean onTurn) {
        Game game = fixture();
        Player actor = game.getPlayers().getFirst(), other = game.getPlayers().getLast();
        addCard(BOWMASTERS, actor);
        game.getPhaseHandler().devModeSet(PhaseType.DRAW, onTurn ? other : actor, 1);
        finish(game);
        chooseDamageTarget(actor, other, () -> draw(other, 1));
        int first = game.getStack().size();
        if (onTurn) {
            chooseDamageTarget(actor, other, () -> draw(other, 2));
            int additional = game.getStack().size();
            resolve(game);
            System.out.printf("TRACE draw-triggers|draw-step|%d|%d|%d|%d%n", first, additional,
                    other.getLife(), counters(army(actor)));
        } else {
            if (first != 1) throw new AssertionError("Off-turn draw trigger count " + first
                    + " with " + other.numDrawnThisDrawStep() + " cards drawn during this step, on turn "
                    + game.getPhaseHandler().isPlayerTurn(other));
            resolve(game);
            System.out.printf("TRACE draw-triggers|off-turn-draw|%d%n", other.getLife());
        }
    }

    private void protectArmy() {
        Game game = fixture();
        Player actor = game.getPlayers().getFirst(), other = game.getPlayers().getLast();
        chooseDamageTarget(actor, other, () -> enter(actor, BOWMASTERS));
        resolve(game);
        Card army = army(actor);
        chooseDamageTarget(actor, army, () -> draw(other, 1));
        resolve(game);
        Card after = army(actor);
        System.out.printf("TRACE draw-triggers|army|%b|%d|%d%n", army.getId() == after.getId(),
                counters(after), after.getDamage());
    }

    private void sourceAndTarget() {
        Game game = fixture();
        Player actor = game.getPlayers().getFirst(), other = game.getPlayers().getLast();
        Card source = addCard(BOWMASTERS, actor), bears = addCard("Grizzly Bears", other);
        finish(game);
        chooseDamageTarget(actor, bears, () -> draw(other, 1));
        game.getAction().moveToHand(bears, null);
        resolve(game);
        boolean illegalArmy = army(actor) != null;

        chooseDamageTarget(actor, other, () -> draw(other, 1));
        game.getAction().moveToGraveyard(source, null);
        resolve(game);
        System.out.printf("TRACE draw-triggers|source-target|%b|%d|%d%n", illegalArmy,
                other.getLife(), counters(army(actor)));
    }

    private void rebalanced() {
        Game game = fixture();
        Player actor = game.getPlayers().getFirst(), other = game.getPlayers().getLast();
        enter(actor, "A-Orcish Bowmasters");
        int entry = game.getStack().size();
        addCardToZone("Stinkweed Imp", other, ZoneType.Graveyard);
        other.runWithController(() -> draw(other, 1), new PlayerControllerAi(game, other, other.getLobbyPlayer()) {
            @Override
            public boolean confirmReplacementEffect(ReplacementEffect effect, SpellAbility ability,
                    GameEntity affected, String question) {
                if (effect.getHostCard().getName().equals("Stinkweed Imp")) return true;
                return super.confirmReplacementEffect(effect, ability, affected, question);
            }
        });
        if (other.getCardsIn(ZoneType.Hand).stream().noneMatch(c -> c.getName().equals("Stinkweed Imp"))) {
            throw new AssertionError("Dredge did not return Stinkweed Imp");
        }
        int dredge = game.getStack().size();
        chooseDamageTarget(actor, other, () -> draw(other, 1));
        int ordinary = game.getStack().size();
        resolve(game);
        System.out.printf("TRACE draw-triggers|rebalanced|%d|%d|%d|%d%n", entry, dredge, ordinary, counters(army(actor)));
    }

    private void drawEvents() {
        Game game = fixture();
        Player actor = game.getPlayers().getFirst(), other = game.getPlayers().getLast();
        addCard("Sheoldred, the Apocalypse", actor);
        Card cavalry = addCard("Atlantean Cavalry", actor);
        finish(game);
        draw(actor, 3);
        if (game.getStack().size() != 4) throw new AssertionError("Missing controller draw triggers");
        resolve(game);
        draw(other, 1);
        resolve(game);
        System.out.printf("TRACE draw-triggers|draw-events|%d|%d|%d%n", actor.getLife(), other.getLife(),
                cavalry.getCounters(CounterEnumType.P1P1));
    }

    public static void main(String[] args) {
        DrawTriggersTrace trace = new DrawTriggersTrace();
        trace.initializeModel();
        trace.entry();
        trace.drawStep(true);
        trace.drawStep(false);
        trace.protectArmy();
        trace.sourceAndTarget();
        trace.rebalanced();
        trace.drawEvents();
    }
}
