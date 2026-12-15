"""The recognizer (issue #404): one strided convolution over the feature rows, a stack of
bidirectional LSTM layers, a linear layer to the alphabet and CTC's blank. README.md has the sizes
and the reasons; export.py writes the weights in the order the on-device runtime reads them.
"""

import torch
import torch.nn as nn

DEFAULTS = dict(n_features=4, conv=64, kernel=7, stride=3, hidden=64, layers=3, n_out=96, dropout=0.1)


class Recognizer(nn.Module):
    def __init__(self, **cfg):
        super().__init__()
        c = dict(DEFAULTS, **cfg)
        self.cfg = c
        self.conv = nn.Conv1d(c["n_features"], c["conv"], c["kernel"], c["stride"], padding=c["kernel"] // 2)
        self.lstm = nn.LSTM(c["conv"], c["hidden"], c["layers"], bidirectional=True, batch_first=True,
                            dropout=c["dropout"] if c["layers"] > 1 else 0.0)
        self.out = nn.Linear(2 * c["hidden"], c["n_out"])

    def frames(self, lengths):
        c = self.cfg
        return (lengths + 2 * (c["kernel"] // 2) - c["kernel"]) // c["stride"] + 1

    def forward(self, x, lengths):
        """x: (batch, T, n_features), zero past each row's length. Returns the log-probabilities
        (batch, T', n_out) and T' per row."""
        h = torch.relu(self.conv(x.transpose(1, 2))).transpose(1, 2)
        n = self.frames(lengths)
        packed = nn.utils.rnn.pack_padded_sequence(h, n.cpu(), batch_first=True, enforce_sorted=False)
        y, _ = self.lstm(packed)
        y, _ = nn.utils.rnn.pad_packed_sequence(y, batch_first=True, total_length=h.shape[1])
        return torch.log_softmax(self.out(y), dim=-1), n


def init_lstm(net, forget_bias=1.0, orthogonal=True):
    """Training's starting weights (the runtime does not see this): each LSTM's forget gate leaning
    open, so the cell keeps what it holds at the start, and recurrent weights that are orthogonal,
    so a step neither grows nor shrinks the state. PyTorch's own start is uniform throughout;
    forget_bias None keeps its biases."""
    h = net.cfg["hidden"]
    with torch.no_grad():
        for name, p in net.lstm.named_parameters():
            if name.startswith("weight_hh") and orthogonal:
                for g in range(4):
                    nn.init.orthogonal_(p[g * h:(g + 1) * h])
            elif name.startswith("bias_ih") and forget_bias is not None:
                p[h:2 * h].fill_(forget_bias)
            elif name.startswith("bias_hh") and forget_bias is not None:
                p[h:2 * h].zero_()


def greedy(logp, n):
    """CTC's best path per row: the most likely output per frame, repeats merged, blanks dropped."""
    best = logp.argmax(-1).cpu().numpy()
    out = []
    for row, k in zip(best, n.cpu().numpy()):
        ids, prev = [], 0
        for v in row[:k]:
            if v != prev and v != 0:
                ids.append(int(v))
            prev = v
        out.append(ids)
    return out
