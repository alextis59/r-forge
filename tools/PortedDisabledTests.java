import java.lang.reflect.Constructor;
import java.lang.reflect.Method;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Set;
import java.util.stream.Collectors;
import org.testng.IAnnotationTransformer;
import org.testng.annotations.ITestAnnotation;

/** Opt in only to disabled upstream methods with a passing native port in this suite. */
public final class PortedDisabledTests implements IAnnotationTransformer {
    private final Set<String> selected;

    public PortedDisabledTests() throws Exception {
        selected = Files.readAllLines(Path.of(System.getProperty("forge.ports.list"))).stream()
                .map(row -> row.split("\t"))
                .filter(columns -> columns.length == 3 && columns[2].equals("disabled"))
                .map(columns -> columns[0])
                .collect(Collectors.toUnmodifiableSet());
    }

    @Override
    public void transform(ITestAnnotation annotation, Class testClass, Constructor constructor, Method method) {
        if (method == null || annotation.getEnabled()) return;
        String id = method.getDeclaringClass().getName() + "." + method.getName();
        if (selected.contains(id)) {
            annotation.setEnabled(true);
            System.out.println("Explicitly enabled original disabled test " + id);
        }
    }
}
