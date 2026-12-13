package forge.ai.simulation;

import forge.game.Game;
import forge.game.ability.AbilityKey;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.List;

public final class CharacteristicAmountTrace extends SimulationTest {
    private Game fixture(String[] own, String[] other, String[] ownHand, String[] otherHand) {
        Game game = initAndCreateGame();
        Player p = game.getPlayers().get(0), q = game.getPlayers().get(1);
        p.setTeam(0);
        q.setTeam(1);
        for (String card : ownHand) addCardToZone(card, p, ZoneType.Hand);
        for (String card : otherHand) addCardToZone(card, q, ZoneType.Hand);
        for (String card : own) addCard(card, p);
        for (String card : other) addCard(card, q);
        finish(game);
        return game;
    }

    private Game fixture(String[] own, String[] other) {
        return fixture(own, other, new String[0], new String[0]);
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
    }

    private static Card find(Player owner, ZoneType zone, String name) {
        return owner.getCardsIn(zone).stream().filter(c -> c.getName().equals(name))
                .findFirst().orElseThrow(() -> new AssertionError("Missing " + name + " in " + zone));
    }

    private static void show(Card card, String step) {
        System.out.printf("TRACE characteristic-amount|%s|%s|%d|%d%n",
                card.getName(), step, card.getNetPower(), card.getNetToughness());
    }

    private static void show(Player player, String name, String step) {
        show(find(player, ZoneType.Battlefield, name), step);
    }

    private static void leave(Player player, String name) {
        var game = player.getGame();
        game.getAction().moveToGraveyard(find(player, ZoneType.Battlefield, name), null);
        finish(game);
    }

    private void battlefield() {
        Game game = fixture(new String[]{"Grizzly Bears", "Beast of Burden", "Ancient Ooze"}, new String[]{"Rumbling Baloth"});
        Player p = game.getPlayers().get(0), q = game.getPlayers().get(1);
        show(p, "Beast of Burden", "all-creatures");
        show(p, "Ancient Ooze", "other-controlled-mana-values");
        leave(q, "Rumbling Baloth");
        show(p, "Beast of Burden", "opposing-creature-left");
        show(p, "Ancient Ooze", "opposing-creature-left");
        leave(p, "Grizzly Bears");
        show(p, "Ancient Ooze", "controlled-creature-left");

        game = fixture(new String[]{"Plague Rats"}, new String[]{"Plague Rats", "Pack Rat"});
        p = game.getPlayers().get(0);
        q = game.getPlayers().get(1);
        show(p, "Plague Rats", "shared-name");
        leave(q, "Plague Rats");
        show(p, "Plague Rats", "same-subtype-different-name");

        game = fixture(new String[]{"Forest", "Forest", "Island", "Awakened Amalgam"}, new String[0]);
        p = game.getPlayers().get(0);
        show(p, "Awakened Amalgam", "distinct-land-names");
        addCard("Snow-Covered Forest", p);
        finish(game);
        show(p, "Awakened Amalgam", "snow-land-has-different-name");

        game = fixture(new String[]{"Yavimaya Kavu"}, new String[]{"Grizzly Bears"});
        p = game.getPlayers().get(0);
        q = game.getPlayers().get(1);
        show(p, "Yavimaya Kavu", "independent-color-counts");
        addCard("Goblin Guide", p);
        finish(game);
        show(p, "Yavimaya Kavu", "red-creature-entered");
        addCard("Llanowar Elves", q);
        finish(game);
        show(p, "Yavimaya Kavu", "green-creature-entered");
    }

    private void mana() {
        Game game = fixture(new String[]{"Forest", "Steam Vents", "Overgrown Tomb", "Aven Trailblazer", "Matca Rioters"}, new String[0]);
        Player p = game.getPlayers().get(0);
        show(p, "Aven Trailblazer", "toughness-only");
        show(p, "Matca Rioters", "dual-land-types");
        addCard("Plains", p);
        finish(game);
        show(p, "Aven Trailblazer", "all-five-types");
        leave(p, "Steam Vents");
        show(p, "Matca Rioters", "dual-land-left");

        game = fixture(new String[]{"Primalcrux", "Grizzly Bears"}, new String[]{"Rumbling Baloth"});
        p = game.getPlayers().get(0);
        show(p, "Primalcrux", "chroma");
        addCard("Safehold Elite", p);
        finish(game);
        show(p, "Primalcrux", "hybrid-symbol");
    }

    private void zones() {
        Game game = fixture(new String[]{"Maro", "Adamaro, First to Desire"}, new String[0],
                new String[]{"Forest", "Island"}, new String[]{"Swamp"});
        Player p = game.getPlayers().get(0), q = game.getPlayers().get(1);
        show(p, "Maro", "own-hand");
        show(p, "Adamaro, First to Desire", "opposing-hand");
        addCardToZone("Plains", q, ZoneType.Hand);
        finish(game);
        show(p, "Adamaro, First to Desire", "opponent-acquired-card");
        show(p, "Maro", "opponent-acquired-card");

        game = fixture(new String[0], new String[0]);
        p = game.getPlayers().get(0);
        q = game.getPlayers().get(1);
        addCardToZone("Shock", p, ZoneType.Graveyard);
        addCardToZone("Consider", p, ZoneType.Graveyard);
        addCardToZone("Lightning Bolt", p, ZoneType.Exile);
        addCardToZone("Ponder", q, ZoneType.Graveyard);
        addCardToZone("Wall of Omens", q, ZoneType.Graveyard);
        Card drake = addCardToZone("Crackling Drake", p, ZoneType.Hand);
        finish(game);
        show(drake, "hand-characteristics");
        addCard("Crackling Drake", p);
        addCard("Nighthawk Scavenger", p);
        finish(game);
        show(p, "Crackling Drake", "graveyard-and-exile");
        show(p, "Nighthawk Scavenger", "only-opposing-graveyard-types");
        game.getAction().exile(find(p, ZoneType.Graveyard, "Shock"), null, AbilityKey.newMap());
        finish(game);
        show(p, "Crackling Drake", "from-graveyard-to-exile");
        game.getAction().moveToHand(find(p, ZoneType.Graveyard, "Consider"), null);
        finish(game);
        show(p, "Crackling Drake", "from-graveyard-to-hand");
        addCardToZone("Memnite", q, ZoneType.Graveyard);
        finish(game);
        show(p, "Nighthawk Scavenger", "multitype-artifact");
    }

    private static void traits(Player owner, String name, String step) {
        Card card = find(owner, ZoneType.Battlefield, name);
        List<String> checked = List.of("Flying", "First Strike", "Vigilance", "Trample", "Haste",
                "Protection from black", "Protection from red", "Lifelink", "Reach", "Indestructible");
        System.out.printf("TRACE characteristic-amount|%s|%s|%s%n", name, step,
                String.join(",", checked.stream().filter(card::hasKeyword).toList()));
    }

    private void grants() {
        Game game = fixture(new String[]{"Aeronaut Tinkerer"}, new String[]{"Sol Ring"});
        Player p = game.getPlayers().get(0), q = game.getPlayers().get(1);
        traits(p, "Aeronaut Tinkerer", "opposing-artifact");
        addCard("Sol Ring", p);
        finish(game);
        traits(p, "Aeronaut Tinkerer", "controlled-artifact");
        leave(p, "Sol Ring");
        traits(p, "Aeronaut Tinkerer", "artifact-left");

        game = fixture(new String[]{"Abzan Battle Priest", "Ainok Artillerist"}, new String[]{"Grizzly Bears"});
        p = game.getPlayers().get(0);
        q = game.getPlayers().get(1);
        find(q, ZoneType.Battlefield, "Grizzly Bears").setCounters(CounterEnumType.P1P1, 1);
        finish(game);
        traits(p, "Ainok Artillerist", "without-counters");
        traits(q, "Grizzly Bears", "opposing-counter");
        Card artillerist = find(p, ZoneType.Battlefield, "Ainok Artillerist");
        artillerist.setCounters(CounterEnumType.P1P1, 1);
        finish(game);
        traits(p, "Ainok Artillerist", "with-counter");
        artillerist.setCounters(CounterEnumType.P1P1, 0);
        finish(game);
        traits(p, "Ainok Artillerist", "counter-removed");

        game = fixture(new String[]{"Adept Watershaper", "Grizzly Bears"}, new String[]{"Grizzly Bears"});
        p = game.getPlayers().get(0);
        q = game.getPlayers().get(1);
        find(p, ZoneType.Battlefield, "Adept Watershaper").setTapped(true);
        Card bears = find(p, ZoneType.Battlefield, "Grizzly Bears");
        bears.setTapped(true);
        find(q, ZoneType.Battlefield, "Grizzly Bears").setTapped(true);
        finish(game);
        traits(p, "Adept Watershaper", "source-tapped");
        traits(p, "Grizzly Bears", "tapped");
        traits(q, "Grizzly Bears", "opponent-tapped");
        bears.setTapped(false);
        finish(game);
        traits(p, "Grizzly Bears", "untapped");

        game = fixture(new String[]{"Grizzly Bears", "Akroma's Memorial"}, new String[0]);
        p = game.getPlayers().get(0);
        traits(p, "Grizzly Bears", "memorial-grants");
        leave(p, "Akroma's Memorial");
        traits(p, "Grizzly Bears", "memorial-left");
    }

    private void etherium() {
        Game game = fixture(new String[]{"Master of Etherium", "Sol Ring", "Memnite", "Grizzly Bears"},
                new String[]{"Memnite"});
        Player p = game.getPlayers().get(0), q = game.getPlayers().get(1);
        show(p, "Master of Etherium", "counts-itself-without-pumping-itself");
        show(p, "Memnite", "controlled-artifact-creature");
        show(q, "Memnite", "opposing-artifact-creature");
        show(p, "Grizzly Bears", "controlled-nonartifact-creature");
        leave(p, "Sol Ring");
        show(p, "Master of Etherium", "noncreature-artifact-left");
    }

    private void dynamicAttachments() {
        Game game = fixture(new String[]{"Grizzly Bears", "Ornithopter"}, new String[]{"Sol Ring"});
        Player p = game.getPlayers().get(0), q = game.getPlayers().get(1);
        Card bears = find(p, ZoneType.Battlefield, "Grizzly Bears");
        addCard("All That Glitters", p).attachToEntity(bears, null, false);
        finish(game);
        show(bears, "glitters-artifact-and-aura");
        addCard("Spear of Heliod", p);
        finish(game);
        show(bears, "glitters-counts-dual-type-once");
        leave(p, "Ornithopter");
        show(bears, "glitters-artifact-left");
        leave(p, "All That Glitters");
        show(bears, "glitters-aura-left");

        game = fixture(new String[]{"Bearded Axe", "Civic Saber"}, new String[]{"Woolly Thoctar", "Bonesplitter"});
        p = game.getPlayers().get(0);
        q = game.getPlayers().get(1);
        Card thoctar = find(q, ZoneType.Battlefield, "Woolly Thoctar");
        find(p, ZoneType.Battlefield, "Bearded Axe").attachToEntity(thoctar, null, false);
        finish(game);
        show(thoctar, "axe-counts-source-controllers-equipment");
        find(p, ZoneType.Battlefield, "Civic Saber").attachToEntity(thoctar, null, false);
        finish(game);
        show(thoctar, "saber-counts-attached-colors");
        leave(p, "Civic Saber");
        show(thoctar, "saber-left-and-axe-recounted");
    }

    private void dynamicTeamEffects() {
        Game game = fixture(new String[]{"Grizzly Bears", "Bear Cub", "Coat of Arms"},
                new String[]{"Universal Automaton", "Pearled Unicorn"});
        Player p = game.getPlayers().get(0), q = game.getPlayers().get(1);
        show(p, "Grizzly Bears", "coat-shared-bear-and-changeling");
        show(q, "Universal Automaton", "coat-changeling-matches-all-three");
        show(q, "Pearled Unicorn", "coat-shares-with-only-changeling");
        leave(q, "Universal Automaton");
        show(p, "Grizzly Bears", "coat-changeling-left");
        show(q, "Pearled Unicorn", "coat-changeling-left");
        leave(p, "Coat of Arms");
        show(p, "Grizzly Bears", "coat-left");

        game = fixture(new String[]{"Akki Underling"}, new String[0],
                new String[]{"Mountain", "Mountain", "Mountain", "Mountain", "Mountain", "Mountain"},
                new String[]{"Forest", "Forest", "Forest", "Forest", "Forest", "Forest", "Forest"});
        p = game.getPlayers().get(0);
        show(p, "Akki Underling", "six-cards-in-hand");
        traits(p, "Akki Underling", "under-seven-cards");
        addCardToZone("Mountain", p, ZoneType.Hand);
        finish(game);
        show(p, "Akki Underling", "seven-cards-in-hand");
        traits(p, "Akki Underling", "seven-cards-grants-first-strike");
        game.getAction().moveToPlay(find(p, ZoneType.Hand, "Mountain"), p, null, AbilityKey.newMap());
        finish(game);
        show(p, "Akki Underling", "after-playing-land");
        traits(p, "Akki Underling", "after-spending-seventh-card");
    }

    public static void main(String[] args) {
        try {
            var trace = new CharacteristicAmountTrace();
            trace.initializeModel();
            trace.battlefield();
            trace.mana();
            trace.zones();
            trace.grants();
            trace.etherium();
            trace.dynamicAttachments();
            trace.dynamicTeamEffects();
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
        System.exit(0);
    }
}
