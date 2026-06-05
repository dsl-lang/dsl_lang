# DSL-Lang Development Workflow

## Branch Structure

### `main` branch
- **Purpose**: Production-ready, stable releases
- **Protection**: Requires 1 approving review
- **Who can merge**: You (organization admin) can bypass, others need approval

### `dev` branch
- **Purpose**: Development and testing branch
- **Protection**: Stricter rules - your approval required for all merges
- **Who can merge**: Only you (organization admin) can approve and merge

---

## Contribution Workflow

### For Contributors:
1. Create a feature branch from `dev`:
   ```bash
   git checkout dev
   git pull origin dev
   git checkout -b feature/my-feature
   ```

2. Make commits and push:
   ```bash
   git push origin feature/my-feature
   ```

3. Create a Pull Request to `dev` (not `main`):
   - Go to: https://github.com/dsl-lang/dsl_lang/pull/new/feature/my-feature?base=dev
   - Describe changes, reference issues
   - Await your review

4. **You will review and either**:
   - Request changes (they make more commits)
   - Approve and merge to `dev`

### For You (Admin):

When reviewing a PR to `dev`:
```bash
# 1. Review the PR on GitHub
# 2. Either request changes or approve
# 3. Merge using the GitHub web UI (you'll be allowed since you're org admin)
# OR merge via CLI:
gh pr merge <PR_NUMBER> --repo dsl-lang/dsl_lang --base dev --merge
```

---

## Branch Protection Rules for `dev`

**Rule ID**: 17312396  
**Name**: dev-protection

### Enforcement for Regular Contributors:
- ✅ **Pull Request Required**: Cannot push directly
- ✅ **Code Owner Review Required**: Your approval is mandatory
- ✅ **1 Approving Review Required**: Only you can approve
- ✅ **No Force Push**: Non-fast-forward pushes blocked
- ✅ **No Deletion**: Branch cannot be deleted

### Bypass for You:
- Organization Admins can bypass all rules
- You can push directly to `dev` if needed
- You can force push if needed (for emergency fixes)
- You can delete and recreate if necessary

---

## Release Cycle: `dev` → `main`

When code is stable and tested in `dev`:

1. Create a PR from `dev` to `main` with release notes
2. Code review and testing in PR
3. Merge to `main` when ready
4. Tag release: `git tag v1.x.x`

---

## Example: New Feature Workflow

```bash
# Developer creates feature branch
git checkout dev
git checkout -b feature/add-tensor-ops

# Make changes, commit
git commit -m "feat: add tensor operations"
git push origin feature/add-tensor-ops

# Create PR to dev (not main!)
# → PR created, awaits your review
# → Samant Sagar (you) reviews code
# → Samant Sagar approves
# → Samant Sagar merges to dev
# → Feature is now in dev branch, visible to testers
```

---

## FAQ

**Q: Can I push directly to dev?**  
A: Yes, as org admin you can bypass the protection rules.

**Q: Can others push directly?**  
A: No, pull request and your approval are required.

**Q: What if someone forgets to create a PR?**  
A: The push will be rejected by the branch protection rule.

**Q: Can I revert a merge to dev?**  
A: Yes, you can push a revert commit directly (as org admin).

**Q: When should we merge dev to main?**  
A: When the code is stable, tested, and ready for release.

---

## Contact

For questions about the workflow, see [CONTRIBUTING.md](CONTRIBUTING.md)
