package forge.ai;

import forge.game.Game;
import forge.card.ColorSet;
import forge.card.MagicColor;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.keyword.Keyword;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;

final class CreatureLayersTrace {
  private static void colorStep(CastingTrace t, Game g, String step, Card body) {
    t.finishSpyAction(g);
    System.out.printf("TRACE color-layer-%s|%s|%d%n", step, body.getName(),
        body.getColor().getColor());
  }

  private static void coloredPump(CastingTrace t, Game g, Player p, Card body, byte color) {
    t.addCardToZone("Plains", p, ZoneType.Hand);
    SpellAbility pump = body.getSpellAbilities().stream()
        .filter(a -> a.isActivatedAbility() && a.getApi() == ApiType.Pump)
        .findFirst().orElseThrow();
    pump.setActivatingPlayer(p);
    if (!((PlayerControllerAi) p.getController()).playWithRollback(pump, null))
      throw new AssertionError("Mongrel discard");
    p.runWithController(() -> t.finishStack(g), new PlayerControllerAi(g, p, p.getLobbyPlayer()) {
      @Override
      public ColorSet chooseColors(String prompt, SpellAbility ability, int min, int max, ColorSet choices) {
        return ColorSet.fromMask(color);
      }
    });
  }

  static void runColors(CastingTrace t) {
    Game g = t.initAndCreateGame();
    Player p = g.getPlayers().get(1);
    Card mongrel = t.addCard("Wild Mongrel", p);
    colorStep(t, g, "printed", mongrel);
    coloredPump(t, g, p, mongrel, MagicColor.RED);
    colorStep(t, g, "pump-before", mongrel);
    Card first = t.addCard("Mycosynth Lattice", p);
    colorStep(t, g, "lattice-after-pump", mongrel);
    coloredPump(t, g, p, mongrel, MagicColor.BLUE);
    colorStep(t, g, "pump-after-lattice", mongrel);
    Card second = t.addCard("Mycosynth Lattice", p);
    colorStep(t, g, "second-lattice", mongrel);
    g.getAction().moveToGraveyard(second, null);
    colorStep(t, g, "remove-second", mongrel);
    g.getEndOfTurn().executeUntil();
    g.getCleanup().executeUntil();
    colorStep(t, g, "pump-expires", mongrel);
    g.getAction().moveToGraveyard(first, null);
    colorStep(t, g, "remove-first", mongrel);

    Card village = t.addCard("Treetop Village", p);
    t.addCards("Forest", 2, p);
    Card lattice = t.addCard("Mycosynth Lattice", p);
    colorStep(t, g, "village-before-animation", village);
    SpellAbility animate = village.getSpellAbilities().stream()
        .filter(a -> a.getApi() == ApiType.Animate).findFirst().orElseThrow();
    animate.setActivatingPlayer(p);
    if (!((PlayerControllerAi) p.getController()).playWithRollback(animate, null))
      throw new AssertionError("Treetop Village animation");
    t.finishStack(g);
    colorStep(t, g, "animation-after-lattice", village);
    t.addCard("Mycosynth Lattice", p);
    colorStep(t, g, "lattice-after-animation", village);
    g.getAction().moveToGraveyard(lattice, null);

    Card forest = p.getCardsIn(ZoneType.Battlefield).stream()
        .filter(c -> c.getName().equals("Forest")).findFirst().orElseThrow();
    t.addCard("Life and Limb", p);
    colorStep(t, g, "limb-after-lattice", forest);
    t.addCard("Mycosynth Lattice", p);
    colorStep(t, g, "lattice-after-limb", forest);

    Game rise = t.initAndCreateGame();
    Player caster = rise.getPlayers().get(1), owner = rise.getPlayers().get(0);
    t.addCards("Swamp", 5, caster);
    t.addCard("Mycosynth Lattice", caster);
    Card elf = t.addCardToZone("Llanowar Elves", owner, ZoneType.Graveyard);
    Card spell = t.addCardToZone("Rise from the Grave", caster, ZoneType.Hand);
    if (!t.cast(spell, caster, sa -> sa.getTargets().add(elf))) throw new AssertionError(spell);
    t.finishStack(rise);
    Card returned = rise.findById(elf.getId());
    colorStep(t, rise, "reanimation-adds-black", returned);
    Card after = t.addCard("Mycosynth Lattice", caster);
    colorStep(t, rise, "lattice-after-reanimation", returned);
    rise.getAction().moveToGraveyard(after, null);
    colorStep(t, rise, "remove-latest-after-reanimation", returned);
  }

  private static Card cast(CastingTrace t, Game g, Player p, String name) {
    Card spell = t.addCardToZone(name, p, ZoneType.Hand);
    if (!t.cast(spell, p, null)) throw new AssertionError(name);
    t.finishStack(g);
    Card permanent = g.findById(spell.getId());
    if (permanent == null || !permanent.isInZone(ZoneType.Battlefield))
      throw new AssertionError(name + " did not enter the battlefield");
    return permanent;
  }

  private static void trace(String step, Player p, String name) {
    Card body =
        p.getCardsIn(ZoneType.Battlefield).stream()
            .filter(c -> c.getName().equals(name))
            .findFirst()
            .orElse(null);
    if (body == null) {
      if (p.getCardsIn(ZoneType.Graveyard).stream().noneMatch(c -> c.getName().equals(name)))
        throw new AssertionError("Missing card " + name + " in " + step);
      System.out.printf("TRACE creature-layer-%s|%s|graveyard%n", step, name);
      return;
    }
    System.out.printf(
        "TRACE creature-layer-%s|%s|%d/%d|%d|%b|%b|%d|%d%n",
        step,
        name,
        body.getNetPower(),
        body.getNetToughness(),
        body.getCounters(CounterEnumType.P1P1),
        body.hasKeyword(Keyword.FLYING),
        body.hasKeyword(Keyword.VIGILANCE),
        body.getManaAbilities().size(),
        body.getReplacementEffects().size());
  }

  private static void dressDown(CastingTrace t) {
    for (String mode : List.of("pump-first", "dress-first", "double-removal")) {
      Game g = t.initAndCreateGame();
      Player p = g.getPlayers().get(0);
      t.addCards("Island", 4, p);
      t.addCards("Plains", 8, p);
      t.addCards("Forest", 2, p);
      for (int i = 0; i < 10; i++) t.addCardToZone("Plains", p, ZoneType.Library);
      int library = p.getCardsIn(ZoneType.Library).size();
      g.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
      Card angel = cast(t, g, p, "Serra Angel");
      if (mode.equals("double-removal")) cast(t, g, p, "Humility");
      for (String step : List.of("first", "second", "end")) {
        if (step.equals("end")) {
          if (!g.getPhaseHandler().devAdvanceToPhase(PhaseType.END_OF_TURN, () -> t.finishStack(g)))
            throw new AssertionError("End step did not begin");
          t.finishSpyAction(g);
          t.finishStack(g);
          if (p.getCardsIn(ZoneType.Graveyard).stream()
              .noneMatch(c -> c.getName().equals("Dress Down")))
            throw new AssertionError("Dress Down did not sacrifice itself");
        } else if (step.equals("first") == mode.equals("pump-first")) {
          Card pump = t.addCardToZone("Ranger's Guile", p, ZoneType.Hand);
          if (!t.cast(pump, p, sa -> sa.getTargets().add(angel))) throw new AssertionError(pump);
          t.finishStack(g);
        } else cast(t, g, p, "Dress Down");
        System.out.printf(
            "TRACE dress-down-%s-%s|%d/%d|%b|%b|%b|%d|%d%n",
            mode,
            step,
            angel.getNetPower(),
            angel.getNetToughness(),
            angel.hasKeyword(Keyword.FLYING),
            angel.hasKeyword(Keyword.VIGILANCE),
            angel.hasKeyword(Keyword.HEXPROOF),
            library - p.getCardsIn(ZoneType.Library).size(),
            p.getCardsIn(ZoneType.Graveyard).stream()
                .filter(c -> c.getName().equals("Dress Down"))
                .count());
      }
    }
  }

  private static void ravager(CastingTrace t) {
    for (String mode : List.of("self", "worker", "land")) {
      Game g = t.initAndCreateGame();
      Player p = g.getPlayers().get(0);
      t.addCards("Forest", 6, p);
      g.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
      Card ravager = cast(t, g, p, "Arcbound Ravager");
      if (mode.equals("worker")) cast(t, g, p, "Arcbound Worker");
      if (mode.equals("land")) t.addCard("Ancient Den", p);
      Card pump = t.addCardToZone("Battlegrowth", p, ZoneType.Hand);
      if (!t.cast(pump, p, sa -> sa.getTargets().add(ravager))) throw new AssertionError(pump);
      t.finishStack(g);
      var ability =
          ravager.getSpellAbilities().stream()
              .filter(
                  a ->
                      a.isActivatedAbility() && a.getApi() == forge.game.ability.ApiType.PutCounter)
              .findFirst()
              .orElseThrow();
      ability.setActivatingPlayer(p);
      if (!((PlayerControllerAi) p.getController()).playWithRollback(ability, null))
        throw new AssertionError("Ravager cost in " + mode);
      t.finishSpyAction(g);
      int items = g.getStack().size();
      t.finishStack(g);
      String paid =
          p.getCardsIn(ZoneType.Graveyard).stream()
              .filter(c -> c.getType().isArtifact())
              .map(Card::getName)
              .findFirst()
              .orElseThrow();
      int counters =
          p.getCardsIn(ZoneType.Battlefield).stream()
              .filter(c -> c.getName().equals("Arcbound Ravager"))
              .mapToInt(c -> c.getCounters(CounterEnumType.P1P1))
              .sum();
      System.out.printf("TRACE ravager-%s|%s|%d|%d%n", mode, paid, items, counters);
    }
  }

  private static void copies(CastingTrace t) {
    for (String name : List.of("Clone", "Spark Double"))
      for (String removal : List.of("none", "Humility", "Dress Down")) {
        var g = t.initAndCreateGame();
        var p = g.getPlayers().get(0);
        t.addCards("Island", 5, p);
        t.addCards("Plains", 5, p);
        t.addCard("Serra Angel", p);
        for (int i = 0; i < 5; i++) t.addCardToZone("Plains", p, ZoneType.Library);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
        var h = !removal.equals("none") ? t.addCard(removal, p) : null;
        t.finishSpyAction(g);
        t.finishStack(g);
        var card = t.addCardToZone(name, p, ZoneType.Hand);
        if (!t.cast(card, p, null)) throw new AssertionError(name);
        t.finishStack(g);
        for (String step : List.of("enter", "leave")) {
          if (step.equals("leave") && h != null) {
            g.getAction().moveToHand(h, null);
            t.finishSpyAction(g);
            t.finishStack(g);
          }
          var c = g.findById(card.getId());
          System.out.printf(
              "TRACE copy-loss-%s-%s-%s|%s|%s|%d/%d%n",
              name,
              removal,
              step,
              c.getName(),
              c.getZone().getZoneType(),
              c.getNetPower(),
              c.getNetToughness());
        }
      }
  }

  private static void modular(CastingTrace t) {
    for (String mode :
        List.of("fixed", "extra", "double", "enemy", "absent", "sunburst", "one-color")) {
      Game g = t.initAndCreateGame();
      Player p = g.getPlayers().get(0), q = g.getPlayers().get(1);
      g.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
      if (mode.equals("extra")) t.addCard("Authority of the Consuls", q);
      if (mode.equals("double")) t.addCard("Doubling Season", p);
      if (mode.equals("sunburst")) {
        for (String land : List.of("Plains", "Island", "Swamp", "Mountain", "Forest", "Wastes"))
          t.addCard(land, p);
      } else {
        t.addCards("Forest", 6, p);
      }
      Card target =
          mode.equals("absent") ? null : t.addCard("Ornithopter", mode.equals("enemy") ? q : p);
      String name =
          mode.equals("sunburst") || mode.equals("one-color")
              ? "Arcbound Wanderer"
              : "Arcbound Worker";
      Card source = cast(t, g, p, name);
      if (mode.equals("extra")) {
        if (!source.isTapped()) throw new AssertionError("Expected the creature to enter tapped");
        Card spell = t.addCardToZone("Burst of Strength", p, ZoneType.Hand);
        if (!t.cast(spell, p, sa -> sa.getTargets().add(source))) throw new AssertionError(spell);
        t.finishStack(g);
        if (source.isTapped())
          throw new AssertionError("Burst of Strength did not untap the creature");
      }
      int counters = source.getCounters(CounterEnumType.P1P1);
      t.addCards("Mountain", 2, p);
      Card shatter = t.addCardToZone("Shatter", p, ZoneType.Hand);
      if (!t.cast(shatter, p, sa -> sa.getTargets().add(source))) throw new AssertionError(shatter);
      g.getStack().resolveStack();
      t.finishSpyAction(g);
      int triggers = g.getStack().size();
      t.finishStack(g);
      System.out.printf(
          "TRACE modular-%s|%d|%d|%d%n",
          mode, counters, triggers, target == null ? 0 : target.getCounters(CounterEnumType.P1P1));
    }
  }

  static long benchmark(CastingTrace t) {
    Game g = t.initAndCreateGame();
    var creatures = new java.util.ArrayList<Card>();
    Player p = g.getPlayers().get(0);
    for (Player side : g.getPlayers()) {
      creatures.add(t.addCard("Serra Angel", side));
      creatures.add(t.addCard("Llanowar Elves", side));
      creatures.add(t.addCard("Air Elemental", side));
    }
    Card source = t.addCardToZone("Humility", p, ZoneType.Hand);
    t.finishSpyAction(g);
    t.finishStack(g);
    long start = System.nanoTime();
    source = g.getAction().moveToPlay(source, null, forge.game.ability.AbilityKey.newMap());
    t.finishSpyAction(g);
    t.finishStack(g);
    for (Card c : creatures) {
      if (c.getNetPower() != 1
          || c.getNetToughness() != 1
          || c.hasKeyword(Keyword.FLYING)
          || !c.getManaAbilities().isEmpty()) throw new AssertionError("active Humility");
    }
    g.getAction().moveToHand(source, null);
    t.finishSpyAction(g);
    t.finishStack(g);
    for (Card c : creatures) {
      boolean elf = c.getName().equals("Llanowar Elves");
      if (c.getNetPower() != (elf ? 1 : 4)
          || c.getNetToughness() != (elf ? 1 : 4)
          || c.hasKeyword(Keyword.FLYING) == elf
          || c.getManaAbilities().size() != (elf ? 1 : 0))
        throw new AssertionError("restored creature");
    }
    return System.nanoTime() - start;
  }

  static void run(CastingTrace t) {
    for (String mode :
        List.of("before", "after", "duplicate", "grant-first", "grant-last", "anthem")) {
      Game g = t.initAndCreateGame();
      Player p = g.getPlayers().get(0);
      t.addCards("Plains", 14, p);
      t.addCards("Island", 5, p);
      t.addCards("Forest", 5, p);
      for (int i = 0; i < 10; i++) t.addCardToZone("Plains", p, ZoneType.Library);
      g.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
      Card first = null;
      if (mode.equals("after")) first = cast(t, g, p, "Humility");
      for (String name : List.of("Serra Angel", "Arcbound Worker", "Llanowar Elves"))
        cast(t, g, p, name);
      if (mode.equals("grant-first")) cast(t, g, p, "Levitation");
      if (mode.equals("anthem")) cast(t, g, p, "Glorious Anthem");
      for (String name : List.of("Serra Angel", "Arcbound Worker", "Llanowar Elves"))
        trace(mode + "-entry", p, name);
      if (first == null) first = cast(t, g, p, "Humility");
      if (mode.equals("grant-last")) cast(t, g, p, "Levitation");
      Card second = mode.equals("duplicate") ? cast(t, g, p, "Humility") : null;
      for (String name : List.of("Serra Angel", "Arcbound Worker", "Llanowar Elves"))
        trace(mode + "-active", p, name);
      g.getAction().moveToHand(first, null);
      t.finishSpyAction(g);
      t.finishStack(g);
      for (String name : List.of("Serra Angel", "Arcbound Worker", "Llanowar Elves"))
        trace(mode + "-removed", p, name);
      if (second != null) {
        g.getAction().moveToHand(second, null);
        t.finishSpyAction(g);
        t.finishStack(g);
        for (String name : List.of("Serra Angel", "Arcbound Worker", "Llanowar Elves"))
          trace(mode + "-restored", p, name);
      }
    }
    modular(t);
    dressDown(t);
    ravager(t);
    copies(t);
  }
}
