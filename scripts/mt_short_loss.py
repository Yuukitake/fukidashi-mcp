"""Completion-only language-model loss with optional incorrect-token penalties."""

import torch
from torch.nn import functional as F


IGNORE = -100


def rejected_labels(prompt_length, chosen_ids, rejected_ids, eos_id):
    labels = [IGNORE] * (prompt_length + len(chosen_ids))
    if rejected_ids is not None:
        for index, (chosen, rejected) in enumerate(zip(chosen_ids, rejected_ids)):
            if chosen != rejected:
                if rejected != eos_id:
                    labels[prompt_length + index] = rejected
                break
    return labels


def completion_loss(model, batch, unlikelihood_weight=0.0):
    shifted_labels = batch["labels"][:, 1:]
    positions = shifted_labels.ne(IGNORE).any(dim=0).nonzero(as_tuple=True)[0]
    if positions.numel() == 0:
        raise ValueError("The batch has no supervised completion tokens")
    logits = model(input_ids=batch["input_ids"], attention_mask=batch["attention_mask"],
                   logits_to_keep=positions, use_cache=False).logits.float()
    labels = shifted_labels.index_select(1, positions)
    loss = F.cross_entropy(logits.reshape(-1, logits.size(-1)), labels.reshape(-1), ignore_index=IGNORE)
    if unlikelihood_weight:
        negative = batch["negative_labels"][:, 1:].index_select(1, positions)
        mask = negative.ne(IGNORE)
        if mask.any():
            probability = logits[mask].softmax(dim=-1).gather(1, negative[mask].unsqueeze(1))
            penalty = -torch.log1p(-probability.clamp(max=1 - torch.finfo(logits.dtype).eps)).mean()
            loss = loss + unlikelihood_weight * penalty
    return loss
