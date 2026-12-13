package forge.ai.simulation;

import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.ability.AbilityFactory;
import forge.game.ability.AbilityKey;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.trigger.TriggerType;
import forge.game.zone.ZoneType;
import forge.util.MyRandom;
import java.util.List;
import java.util.Random;
import java.util.function.Consumer;

public final class CoinFlipTrace extends SimulationTest {
    private Game fixture() {
        Game game = initAndCreateGame();
        Player player = game.getPlayers().get(1);
        player.setTeam(1);
        game.getPlayers().get(0).setTeam(0);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, player);
        for (int i = 0; i < 10; i++) addCardToZone("Island", player, ZoneType.Library);
        return game;
    }

    private static Player actor(Game game) { return game.getPlayers().get(1); }

    private static void faces(boolean... heads) {
        MyRandom.setRandom(new Random(0) {
            int index;
            @Override
            public int nextInt() {
                return index < heads.length ? (heads[index++] ? Integer.MIN_VALUE : 0) : super.nextInt();
            }
        });
    }

    private static void choose(Player player, boolean callHeads, boolean keepHeads) {
        Game game = player.getGame();
        var controller = new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
            @Override
            public boolean chooseBinary(SpellAbility spell, String prompt, BinaryChoiceType type, Boolean fallback) {
                return type == BinaryChoiceType.HeadsOrTails ? callHeads
                        : super.chooseBinary(spell, prompt, type, fallback);
            }
            @Override
            public boolean chooseFlipResult(SpellAbility spell, Player flipper, boolean call) {
                return keepHeads;
            }
        };
        player.addController(game.getNextTimestamp(), player, controller, false);
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) { }
    }

    private static void resolve(Game game) {
        game.getStack().resolveStack();
        finish(game);
    }

    private static void play(Player player, SpellAbility ability, Consumer<SpellAbility> choice) {
        ability.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(ability, choice)) {
            throw new AssertionError("Could not play " + ability.getHostCard().getName());
        }
        finish(player.getGame());
    }

    private static void trace(Game game, String scenario, String step, int sourceId) {
        Player player = actor(game);
        var tokens = player.getCardsIn(ZoneType.Battlefield).stream()
                .filter(Card::isToken).map(Card::getName).sorted().toList();
        Card found = game.findById(sourceId);
        System.out.printf("TRACE coin-flip|%s|%s|%d|%d|%d|%d|%d|%s|%s%n",
                scenario, step, game.getStack().size(), player.getNumFlipsThisTurn(), player.getLife(),
                player.getCardsIn(ZoneType.Hand).size(), game.getPhaseHandler().getExtraTurnForPlayer(player),
                found.getZone().getZoneType(), String.join(",", tokens));
    }

    private void upkeep() {
        for (String scenario : List.of("crypt-loss", "crypt-win", "crypt-left", "tails-call", "thumb", "thumb-keep-loss")) {
            Game game = fixture();
            Player player = actor(game), other = game.getPlayers().get(0);
            Card crypt = addCard("Mana Crypt", player);
            if (scenario.startsWith("thumb")) {
                addCard("Krark's Thumb", player);
                addCard("Tavern Scoundrel", player);
            }
            choose(player, !scenario.equals("tails-call"), !scenario.equals("thumb-keep-loss"));
            game.getPhaseHandler().devModeSet(PhaseType.UPKEEP, player);
            game.getAction().checkStateEffects(true);
            game.getTriggerHandler().runTrigger(TriggerType.Phase, AbilityKey.mapFromPlayer(player), false);
            finish(game);
            trace(game, scenario, "trigger", crypt.getId());
            if (scenario.equals("crypt-left")) {
                addCards("Plains", 2, other);
                play(other, addCardToZone("Disenchant", other, ZoneType.Hand).getFirstSpellAbility(),
                        spell -> spell.getTargets().add(crypt));
                resolve(game);
                trace(game, scenario, "removed", crypt.getId());
            }
            if (scenario.startsWith("thumb")) faces(false, true);
            else faces(scenario.equals("crypt-win"));
            resolve(game);
            trace(game, scenario, "flipped", crypt.getId());
            if (!game.getStack().isEmpty()) {
                resolve(game);
                trace(game, scenario, "reaction", crypt.getId());
            }
        }
    }

    private void printed() {
        for (boolean heads : List.of(true, false)) {
            String result = heads ? "win" : "loss";
            for (String name : List.of("Stitch in Time", "Sorcerer's Strongbox", "Bottle of Suleiman", "Wild Wurm")) {
                Game game = fixture();
                Player player = actor(game);
                choose(player, true, true);
                boolean activated = name.equals("Sorcerer's Strongbox") || name.equals("Bottle of Suleiman");
                addCards("Island", 2, player);
                addCards("Mountain", 2, player);
                Card card = addCardToZone(name, player, activated ? ZoneType.Battlefield : ZoneType.Hand);
                var spell = activated ? card.getSpellAbilities().stream()
                        .filter(ability -> ability.getApi() == ApiType.FlipCoin).findFirst().orElseThrow()
                        : card.getFirstSpellAbility();
                play(player, spell, ability -> {});
                String scenario = name + "-" + result;
                trace(game, scenario, "announced", card.getId());
                faces(heads);
                resolve(game);
                if (name.equals("Wild Wurm")) {
                    trace(game, scenario, "entered", card.getId());
                    resolve(game);
                }
                trace(game, scenario, "resolved", card.getId());
            }
        }
    }

    private void batches() {
        for (boolean called : List.of(true, false)) {
            Game game = fixture();
            Player player = actor(game);
            Card source = addCard("Sol Ring", player);
            addCard("Tavern Scoundrel", player);
            Card witness = addCard("Chira, All In", player);
            source.setSVar("Draw", "DB$ Draw | Defined$ You | NumCards$ 1");
            source.setSVar("Damage", "DB$ DealDamage | Defined$ You | NumDmg$ 2");
            String script = called ? "AB$ FlipCoin | Cost$ T | FlipUntilYouLose$ True | WinSubAbility$ Draw | LoseSubAbility$ Damage"
                    : "AB$ FlipCoin | Cost$ T | NoCall$ True | Amount$ 3 | HeadsSubAbility$ Draw | TailsSubAbility$ Damage";
            var effect = AbilityFactory.getAbility(script, source);
            choose(player, true, true);
            finish(game);
            play(player, effect, ability -> {});
            faces(true, true, false);
            String scenario = called ? "until-loss" : "uncalled";
            resolve(game);
            trace(game, scenario, "flipped", source.getId());
            while (!game.getStack().isEmpty()) resolve(game);
            trace(game, scenario, "resolved", source.getId());
            long tapped = player.getCardsIn(ZoneType.Battlefield).stream()
                    .filter(card -> card.isToken() && card.isTapped()).count();
            System.out.printf("TRACE coin-flip|%s|batch-reaction|%d|%d%n", scenario, witness.getNetPower(), tapped);
        }
    }

    public static void main(String[] args) {
        try {
            var trace = new CoinFlipTrace();
            trace.initializeModel();
            trace.upkeep();
            trace.printed();
            trace.batches();
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
        System.exit(0);
    }
}
