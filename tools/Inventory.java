// Run with a JDK. Parsing the pinned sources needs no Maven build or Forge dependencies.
import com.sun.source.tree.*;
import com.sun.source.util.JavacTask;
import javax.lang.model.element.Modifier;
import javax.tools.*;
import java.nio.file.*;
import java.util.*;
import java.util.stream.*;

class Inventory {
    static AnnotationTree test(ModifiersTree mods) {
        return mods.getAnnotations().stream().filter(a -> a.getAnnotationType().toString().equals("Test"))
            .findFirst().orElse(null);
    }

    static boolean disabled(AnnotationTree annotation) {
        return annotation != null && annotation.getArguments().stream()
            .anyMatch(a -> a.toString().replace(" ", "").equals("enabled=false"));
    }

    static void collect(ClassTree type, String owner, List<String> rows, String file) {
        AnnotationTree suite = test(type.getModifiers());
        for (Tree member : type.getMembers()) {
            if (member instanceof ClassTree nested)
                collect(nested, owner + "." + nested.getSimpleName(), rows, file);
            if (!(member instanceof MethodTree m) || m.getReturnType() == null) continue;
            AnnotationTree method = test(m.getModifiers());
            boolean implicit = suite != null && m.getModifiers().getFlags().contains(Modifier.PUBLIC)
                && m.getReturnType().toString().equals("void") && m.getModifiers().getAnnotations().isEmpty();
            if (method == null && !implicit) continue;
            rows.add(owner + "." + m.getName() + "\t" +
                (disabled(method) || disabled(suite) ? "disabled" : "enabled") + "\t" + file);
        }
    }

    public static void main(String[] args) throws Exception {
        Path root = Path.of(args[0]).toRealPath();
        Process git = new ProcessBuilder("git", "-C", root.toString(), "rev-parse", "HEAD").start();
        if (!new String(git.getInputStream().readAllBytes()).trim().equals("583714b8bfbd9cb04f8bc39ad95861190caf7691") || git.waitFor() != 0)
            throw new IllegalArgumentException("Expected the Forge 2.0.16 commit");
        Process ls = new ProcessBuilder("git", "-C", root.toString(), "ls-tree", "-r", "--name-only", "HEAD").start();
        var paths = ls.inputReader().lines().filter(s -> s.contains("/test/") && s.endsWith(".java")).map(root::resolve).toList();
        if (ls.waitFor() != 0 || paths.isEmpty()) throw new IllegalStateException("Cannot list upstream tests");
        var compiler = ToolProvider.getSystemJavaCompiler();
        var errors = new DiagnosticCollector<JavaFileObject>();
        try (var files = compiler.getStandardFileManager(errors, null, null)) {
            JavacTask task = (JavacTask) compiler.getTask(null, files, errors, List.of("-proc:none"), null, files.getJavaFileObjectsFromPaths(paths));
            var rows = new ArrayList<String>();
            for (CompilationUnitTree unit : task.parse()) {
                String file = root.relativize(Path.of(unit.getSourceFile().toUri())).toString();
                for (Tree decl : unit.getTypeDecls())
                    if (decl instanceof ClassTree t) collect(t, unit.getPackageName() + "." + t.getSimpleName(), rows, file);
            }
            if (errors.getDiagnostics().stream().anyMatch(d -> d.getKind() == Diagnostic.Kind.ERROR))
                throw new IllegalStateException(errors.getDiagnostics().toString());
            Collections.sort(rows);
            rows.forEach(System.out::println);
        }
    }
}
