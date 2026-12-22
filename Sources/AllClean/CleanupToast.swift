import Foundation

/// The toast after a cleanup. When things went to the Trash, it offers two buttons: empty from
/// the Trash only what this cleanup moved there, or put it all back. The engine keeps the list
/// for the session and never touches anything else in the Trash.
@MainActor
enum CleanupToast {
    static func show(_ message: String, receipt: Engine.Receipt?, freed: Int64) {
        guard let receipt, receipt.count > 0 else {
            AppModel.shared.toast = message
            return
        }
        AppModel.shared.showToast(message, actions: [
            AppModel.ToastAction(title: tr("Esvaziar da Lixeira", "Empty from Trash", "Vaciar de la Papelera")) {
                CleanupToast.emptyFromTrash(receipt, freed: freed)
            },
            AppModel.ToastAction(title: tr("Desfazer", "Undo", "Deshacer")) {
                CleanupToast.putBack(receipt)
            },
        ])
    }

    private static func emptyFromTrash(_ receipt: Engine.Receipt, freed: Int64) {
        Task.detached(priority: .userInitiated) {
            let outcome = Engine.emptyFromTrash(receipt)
            await MainActor.run {
                AppModel.shared.toast = outcome.map { CleanupToast.emptiedMessage($0, freed: freed) }
                    ?? CleanupToast.failedMessage
                TrashesModel.shared.load(quietly: true)
            }
        }
    }

    private static func putBack(_ receipt: Engine.Receipt) {
        Task.detached(priority: .userInitiated) {
            let outcome = Engine.putBack(receipt)
            await MainActor.run {
                AppModel.shared.toast = outcome.map { CleanupToast.putBackMessage($0) } ?? CleanupToast.failedMessage
                TrashesModel.shared.load(quietly: true)
            }
        }
    }

    private static var failedMessage: String {
        tr("Não deu para mexer na Lixeira agora.", "The Trash couldn't be changed right now.",
           "No se pudo cambiar la Papelera ahora.")
    }

    private static func emptiedMessage(_ outcome: Engine.ReceiptOutcome, freed: Int64) -> String {
        var message: String
        if outcome.done.isEmpty {
            message = tr("Esses itens já não estavam na Lixeira.", "Those items were no longer in the Trash.",
                         "Esos elementos ya no estaban en la Papelera.")
        } else {
            let size = Fmt.bytes(freed)
            message = tr("Pronto, ≈ \(size) liberados. O resto da Lixeira ficou como estava.",
                         "Done, ≈ \(size) freed. Everything else in the Trash stayed.",
                         "Listo, ≈ \(size) liberados. El resto de la Papelera quedó igual.")
        }
        let left = outcome.failed.count
        if left > 0 {
            message += " " + tr(left == 1 ? "1 item continua na Lixeira." : "\(left) itens continuam na Lixeira.",
                                left == 1 ? "1 item is still in the Trash." : "\(left) items are still in the Trash.",
                                left == 1 ? "1 elemento sigue en la Papelera." : "\(left) elementos siguen en la Papelera.")
        }
        return message
    }

    private static func putBackMessage(_ outcome: Engine.ReceiptOutcome) -> String {
        let back = outcome.done.count
        var message: String
        if back == 0 {
            message = tr("Nada voltou para o lugar.", "Nothing went back.", "Nada volvió a su lugar.")
        } else {
            message = tr(back == 1 ? "1 item voltou para o lugar." : "\(back) itens voltaram para o lugar.",
                         back == 1 ? "1 item went back." : "\(back) items went back.",
                         back == 1 ? "1 elemento volvió a su lugar." : "\(back) elementos volvieron a su lugar.")
            message += " " + tr("Analise de novo para vê-los na lista.", "Scan again to see them on the list.",
                                "Analiza de nuevo para verlos en la lista.")
        }
        if !outcome.failed.isEmpty {
            message += " " + tr("Os que já têm outro com o mesmo nome no lugar ficaram na Lixeira.",
                                "Those whose place now holds something with the same name stayed in the Trash.",
                                "Los que ya tienen otro con el mismo nombre en su lugar se quedaron en la Papelera.")
        }
        return message
    }
}
