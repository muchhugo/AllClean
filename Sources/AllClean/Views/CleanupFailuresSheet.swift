import SwiftUI

/// One item a cleanup left where it was, with the engine's reason when it gave one.
struct CleanupFailure: Identifiable, Hashable {
    let path: String
    /// The engine's code, like "inUse". Nil from older engines or when it couldn't tell.
    let reason: String?

    var id: String { path }

    var name: String { (path as NSString).lastPathComponent }

    /// Why it stayed, in a short sentence.
    var reasonText: String {
        switch reason {
        case "inUse":
            return tr("Está em uso por outro programa.", "Another program is using it.",
                      "Otro programa lo está usando.")
        case "noPermission":
            return tr("O sistema não deu permissão para remover.", "The system didn't allow removing it.",
                      "El sistema no dio permiso para quitarlo.")
        case "protected":
            return tr("Está em Nunca apagar.", "It's in Never delete.", "Está en Nunca borrar.")
        case "outsidePlaces":
            return tr("Fica fora dos lugares que o AllClean limpa.", "It's outside the places AllClean cleans.",
                      "Está fuera de los lugares que AllClean limpia.")
        case "worktreeChanged":
            return tr("A worktree recebeu mudanças depois da análise ou está travada.",
                      "The worktree got changes after the scan, or it's locked.",
                      "El worktree recibió cambios después del análisis o está bloqueado.")
        case "keptCopyGone":
            return tr("A cópia que ia ficar não está mais lá, então esta ficou.",
                      "The copy to keep is gone, so this one stayed.",
                      "La copia que iba a quedarse ya no está, así que esta se quedó.")
        default:
            return tr("O sistema recusou sem dizer o motivo.", "The system refused without saying why.",
                      "El sistema lo rechazó sin decir por qué.")
        }
    }
}

/// The list behind the toast's "Ver detalhes": what the last cleanup left and why.
struct CleanupFailuresSheet: View {
    @ObservedObject private var model = AppModel.shared
    @Environment(\.dismiss) private var dismiss

    private var subtitle: String {
        let count = model.cleanupFailures.count
        return count == 1
            ? tr("1 item continua no lugar.", "1 item stayed where it was.", "1 elemento sigue en su sitio.")
            : tr("\(count) itens continuam no lugar.", "\(count) items stayed where they were.",
                 "\(count) elementos siguen en su sitio.")
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            VStack(alignment: .leading, spacing: Space.xs) {
                Text(tr("O que não saiu", "What didn't go", "Lo que no se fue"))
                    .font(.title3.weight(.semibold))
                Text(subtitle)
                    .font(.callout)
                    .foregroundStyle(.secondary)
            }
            List(model.cleanupFailures) { failure in
                VStack(alignment: .leading, spacing: 2) {
                    Text(failure.name)
                        .font(.body.weight(.medium))
                        .lineLimit(1)
                    Text(failure.reasonText)
                        .font(.callout)
                        .foregroundStyle(.secondary)
                    Text(Fmt.tildePath(failure.path))
                        .font(.caption)
                        .foregroundStyle(.tertiary)
                        .lineLimit(1)
                        .truncationMode(.middle)
                        .textSelection(.enabled)
                }
                .padding(.vertical, 2)
                .accessibilityElement(children: .combine)
            }
            .listStyle(.inset)
            .frame(minHeight: 160, maxHeight: 320)
            HStack {
                Spacer()
                Button(tr("OK", "OK", "OK")) { dismiss() }
                    .keyboardShortcut(.defaultAction)
            }
        }
        .padding(Space.xl)
        .frame(width: 520)
    }
}
